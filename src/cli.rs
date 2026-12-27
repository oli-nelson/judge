//! Claude Code and Gemini CLI run inside the same outer sandbox as Codex.
//! Only the selected login and disposable workspace cross that boundary.
use crate::{Error, Request, api, codex, policy::Backend};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub struct Launcher {
    program: PathBuf,
    // npm Gemini installations need a trusted Node runtime and package tree.
    script: Option<PathBuf>,
}

enum Login {
    Claude(String),
    GeminiToken(String),
    GeminiFile(PathBuf),
}

fn token(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .filter(|v| !v.is_empty() && v.bytes().all(|c| c.is_ascii_graphic()))
}

impl Login {
    fn load(kind: Backend) -> Result<Self, Error> {
        match kind {
            Backend::ClaudeCode => token("CLAUDE_CODE_OAUTH_TOKEN")
                .map(Self::Claude)
                .ok_or(Error::ProviderAuth),
            Backend::GeminiCli => {
                if let Some(value) = token("GOOGLE_CLOUD_ACCESS_TOKEN") {
                    return Ok(Self::GeminiToken(value));
                }
                let path = env::home_dir()
                    .ok_or(Error::ProviderAuth)?
                    .join(".gemini/oauth_creds.json")
                    .canonicalize()
                    .map_err(|_| Error::ProviderAuth)?;
                let data: Value =
                    serde_json::from_slice(&fs::read(&path).map_err(|_| Error::ProviderAuth)?)
                        .map_err(|_| Error::ProviderAuth)?;
                if !["access_token", "refresh_token"]
                    .iter()
                    .any(|k| data[k].as_str().is_some_and(|s| !s.is_empty()))
                {
                    return Err(Error::ProviderAuth);
                }
                Ok(Self::GeminiFile(path))
            }
            _ => Err(Error::Unsupported),
        }
    }
}

fn trusted_file(path: PathBuf) -> Result<PathBuf, Error> {
    let path = path.canonicalize().map_err(|_| Error::Unsupported)?;
    if !path.is_file() {
        return Err(Error::Unsupported);
    }
    Ok(path)
}

impl Launcher {
    pub fn resolve(home: &Path, kind: Backend) -> Result<Self, Error> {
        let bin = home.join("bin");
        let name = match kind {
            Backend::ClaudeCode => "claude",
            Backend::GeminiCli => "gemini",
            _ => return Err(Error::Unsupported),
        };
        let native = |name| trusted_file(bin.join(format!("{name}{}", env::consts::EXE_SUFFIX)));
        let entry = if kind == Backend::GeminiCli && bin.join("gemini.js").is_file() {
            trusted_file(bin.join("gemini.js"))?
        } else {
            native(name)?
        };
        if kind == Backend::GeminiCli && entry.extension().is_some_and(|e| e == "js" || e == "mjs")
        {
            return Ok(Self {
                program: native("node")?,
                script: Some(entry),
            });
        }
        #[cfg(windows)]
        if !entry
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            return Err(Error::Unsupported);
        }
        Ok(Self {
            program: entry,
            script: None,
        })
    }

    pub fn fingerprint(&self) -> Result<Value, Error> {
        fn digest(path: &Path) -> Result<String, Error> {
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            std::io::copy(&mut fs::File::open(path)?, &mut hasher)?;
            Ok(format!("{:x}", hasher.finalize()))
        }
        Ok(json!({
            "program_sha256":digest(&self.program)?,
            "script_sha256":self.script.as_deref().map(digest).transpose()?,
        }))
    }

    pub fn judge(&self, request: Request<'_>) -> Result<Value, Error> {
        let login = Login::load(request.policy.model.backend)?;
        self.execute(request, login)
    }

    fn execute(&self, r: Request<'_>, login: Login) -> Result<Value, Error> {
        let temp = codex::workspace()?;
        let home = temp.path().join("home");
        let inputs = temp.path().join("inputs");
        fs::create_dir(&home)?;
        fs::create_dir(&inputs)?;
        let mut cmd = codex::sandbox(&home, &inputs)?;
        let mut access = codex::access_rules();
        let mut grant = |path: &Path, mode: &str| -> Result<(), Error> {
            access[path.to_str().ok_or(Error::Unsupported)?] = json!(mode);
            Ok(())
        };
        grant(&home, "write")?;
        grant(&inputs, "read")?;
        grant(&self.program, "read")?;
        cmd.arg(&self.program);
        if let Some(script) = &self.script {
            // Grant only the installed package, never the surrounding bin directory.
            let package = script
                .ancestors()
                .find(|p| {
                    p.file_name().is_some_and(|n| n == "gemini-cli")
                        && p.join("package.json").is_file()
                })
                .ok_or(Error::Unsupported)?;
            grant(package, "read")?;
            cmd.arg(script);
        }
        if let Login::GeminiFile(path) = &login {
            grant(path, "read")?;
        }
        let domains = match &login {
            Login::Claude(_) => json!({"api.anthropic.com":"allow"}),
            _ => json!({"cloudcode-pa.googleapis.com":"allow","oauth2.googleapis.com":"allow",
                "www.googleapis.com":"allow"}),
        };
        let profile = toml::to_string(&json!({
            "features":{"network_proxy":true},
            "permissions":{"judge":{"filesystem":access,"network":{"enabled":true,"domains":domains}}}
        })).map_err(|_| Error::Unsupported)?;
        fs::write(home.join("config.toml"), profile)?;
        let mut stdin = tempfile::tempfile_in(temp.path())?;
        let mut stdout = tempfile::tempfile_in(temp.path())?;
        configure(&mut cmd, &r, login, &home, &inputs, &mut stdin)?;
        use std::io::Seek;
        stdin.rewind()?;
        cmd.stdin(stdin)
            .stdout(stdout.try_clone()?)
            .stderr(Stdio::null());
        codex::run(cmd, r.policy.model.timeout_seconds)?;
        stdout.rewind()?;
        let mut output = Vec::new();
        const LIMIT: u64 = 4 * 1024 * 1024;
        stdout.take(LIMIT + 1).read_to_end(&mut output)?;
        if output.len() as u64 > LIMIT {
            return Err(Error::InvalidResponse);
        }
        parse(r.policy.model.backend, &output)
    }
}

fn configure(
    cmd: &mut Command,
    r: &Request<'_>,
    login: Login,
    home: &Path,
    inputs: &Path,
    mut stdin: impl Write,
) -> Result<(), Error> {
    let model = &r.policy.model;
    // Keep rubric and output constraints in a read-only file, out of stdin and argv.
    let system = inputs.join("instructions.md");
    fs::write(
        &system,
        format!(
            "{}\nReturn only one JSON object matching this schema. No markdown or commentary.\n{}",
            r.instructions, r.schema
        ),
    )?;
    match login {
        Login::Claude(token) => {
            cmd.env("CLAUDE_CODE_OAUTH_TOKEN", token)
                .env("CLAUDE_CONFIG_DIR", home.join(".claude"))
                .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
                .env("DISABLE_AUTOUPDATER", "1")
                .arg("--system-prompt-file")
                .arg(&system)
                .args([
                    "--print",
                    "--input-format",
                    "stream-json",
                    "--output-format",
                    "stream-json",
                    "--verbose",
                    "--no-session-persistence",
                    "--restricted",
                    "--disable-slash-commands",
                    "--strict-mcp-config",
                    "--setting-sources",
                    "",
                    "--tools",
                    "",
                    "--permission-mode",
                    "dontAsk",
                    "--model",
                    &model.name,
                ]);
            if model.reasoning != "default" {
                cmd.args(["--effort", &model.reasoning]);
            }
            // Stream JSON carries image blocks without exposing them or the rubric in argv.
            writeln!(
                stdin,
                "{}",
                json!({"type":"user","message":{"role":"user","content":api::anthropic_content(r)}})
            )?;
        }
        login => {
            match login {
                Login::GeminiToken(t) => {
                    cmd.env("GOOGLE_CLOUD_ACCESS_TOKEN", t);
                }
                Login::GeminiFile(p) => {
                    cmd.env("GOOGLE_APPLICATION_CREDENTIALS", p);
                }
                _ => return Err(Error::Unsupported),
            }
            let dir = home.join(".gemini");
            fs::create_dir(&dir)?;
            let settings = json!({
                "security":{"auth":{"selectedType":"oauth-personal"}},
                "tools":{"core":[]}, "mcpServers":{}, "mcp":{"allowed":[]},
                "skills":{"enabled":false},"hooksConfig":{"enabled":false},
                "experimental":{"enableAgents":false},
                "admin":{"extensions":{"enabled":false},"mcp":{"enabled":false}},
                "telemetry":{"enabled":false},"general":{"enableAutoUpdate":false},
                "model":{"maxSessionTurns":1}
            });
            fs::write(dir.join("settings.json"), settings.to_string())?;
            cmd.env("GOOGLE_GENAI_USE_GCA", "true")
                .env("GEMINI_SYSTEM_MD", &system)
                .env("GEMINI_CLI_NO_RELAUNCH", "true")
                .env("CI", "true")
                .args([
                    "--model",
                    &model.name,
                    "--output-format",
                    "json",
                    "--prompt",
                    "Review the supplied evidence.",
                ]);
            // Gemini expands @paths before sending the prompt. Only generate
            // references to neutral, zero-padded PNGs in the disposable cwd.
            if !r.images.is_empty() {
                writeln!(stdin, "Images in label order:")?;
            }
            for (i, png) in r.images.iter().enumerate() {
                let name = format!("image_{i:02}.png");
                fs::write(inputs.join(&name), png)?;
                writeln!(stdin, "@{name}")?;
            }
            writeln!(stdin, "{}", r.user_input.replace('@', r"\u0040"))?;
        }
    }
    Ok(())
}

fn parse(kind: Backend, output: &[u8]) -> Result<Value, Error> {
    let data: Value = match kind {
        Backend::ClaudeCode => {
            let mut result = None;
            for line in output
                .split(|b| *b == b'\n')
                .filter(|l| !l.iter().all(u8::is_ascii_whitespace))
            {
                let event: Value =
                    serde_json::from_slice(line).map_err(|_| Error::InvalidResponse)?;
                if event["type"] == "result" {
                    if result.is_some()
                        || event["subtype"] != "success"
                        || event["is_error"] != false
                    {
                        return Err(Error::Backend);
                    }
                    result = Some(event["result"].clone());
                }
            }
            result.ok_or(Error::InvalidResponse)?
        }
        Backend::GeminiCli => {
            let event: Value =
                serde_json::from_slice(output).map_err(|_| Error::InvalidResponse)?;
            if !event["error"].is_null() {
                return Err(Error::Backend);
            }
            event["response"].clone()
        }
        _ => return Err(Error::Unsupported),
    };
    serde_json::from_str(data.as_str().ok_or(Error::InvalidResponse)?)
        .map_err(|_| Error::InvalidResponse)
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
