use crate::{Error, ModelBackend, Request, policy::Policy};
use process_wrap::std::CommandWrap;
use serde_json::{Value, json};
#[cfg(unix)]
use std::os::unix::fs::symlink;
#[cfg(windows)]
use std::os::windows::fs::symlink_file as symlink;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub struct Codex;
pub const VERSION: &str = "0.180.0";
// Do not search the submitting project's PATH for a program that gets login access.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const BINARY: &str = "/opt/homebrew/Caskroom/codex/0.180.0/bin/codex";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const BINARY: &str = "/usr/local/Caskroom/codex/0.180.0/bin/codex";
#[cfg(target_os = "linux")]
const BINARY: &str = "/opt/codex/0.180.0/bin/codex";
#[cfg(windows)]
const BINARY: &str = r"C:\Program Files\Codex\0.180.0\bin\codex.exe";

pub fn workspace() -> Result<tempfile::TempDir, Error> {
    #[cfg(target_os = "macos")]
    let parent = PathBuf::from("/private/tmp");
    #[cfg(target_os = "linux")]
    let parent = PathBuf::from("/var/tmp");
    #[cfg(windows)]
    let parent = env::temp_dir();
    Ok(tempfile::Builder::new()
        .prefix("judge-")
        .tempdir_in(parent)?)
}

pub fn access_rules() -> Value {
    let mut access = json!({":minimal":"read"});
    if cfg!(unix) {
        access[":slash_tmp"] = json!("deny");
    }
    access
}

fn subscription() -> Result<PathBuf, Error> {
    let path = env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|p| p.join(".codex")))
        .ok_or(Error::Auth)?
        .join("auth.json");
    let path = path.canonicalize().map_err(|_| Error::Auth)?;
    let data: Value = serde_json::from_slice(&fs::read(&path).map_err(|_| Error::Auth)?)
        .map_err(|_| Error::Auth)?;
    if data["auth_mode"] != "chatgpt"
        || !data["OPENAI_API_KEY"].is_null()
        || !data["tokens"].is_object()
    {
        return Err(Error::Auth);
    }
    Ok(path)
}

pub fn endpoint(url: &str) -> Result<&str, Error> {
    let rest = url.strip_prefix("https://").ok_or(Error::Unsupported)?;
    let host = rest.split('/').next().ok_or(Error::Unsupported)?;
    if !host.contains('.')
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        || url.contains(['?', '#', '@', '\\'])
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(Error::Unsupported);
    }
    Ok(host)
}

fn profile(home: &Path, inputs: &Path, auth: &Path, domains: Value) -> Result<String, Error> {
    // Pass paths through TOML serialization, never interpolate them as configuration.
    let mut access = access_rules();
    access[BINARY] = json!("read");
    for (path, mode) in [
        (home, "write"),
        (inputs, "read"),
        (auth, "read"),
        (&home.join("skills"), "deny"),
    ] {
        access[path.to_str().ok_or(Error::Unsupported)?] = json!(mode);
    }
    toml::to_string(&json!({
        "features":{"network_proxy":true},
        "permissions":{"judge":{
            "filesystem":access,
            "network":{"enabled":true,"domains":domains}
        }}
    }))
    .map_err(|_| Error::Unsupported)
}

pub fn run(cmd: Command, seconds: u64) -> Result<(), Error> {
    let mut cmd = CommandWrap::from(cmd);
    #[cfg(unix)]
    cmd.wrap(process_wrap::std::ProcessGroup::leader());
    #[cfg(windows)]
    cmd.wrap(process_wrap::std::JobObject);
    let mut child = cmd.spawn().map_err(|_| Error::Unsupported)?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(Error::Backend)
                };
            }
            Ok(None) if started.elapsed() < Duration::from_secs(seconds) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            result => {
                let _ = child.kill();
                return Err(if result.is_err() {
                    Error::Backend
                } else {
                    Error::Timeout
                });
            }
        }
    }
}

pub fn sandbox(home: &Path, inputs: &Path) -> Result<Command, Error> {
    // Codex refuses to stage its platform helpers when CODEX_HOME is itself TMPDIR.
    let tmp = home.join("tmp");
    fs::create_dir(&tmp)?;
    let mut cmd = Command::new(BINARY);
    cmd.env_clear();
    #[cfg(unix)]
    cmd.env("PATH", "/usr/bin:/bin");
    #[cfg(target_os = "macos")]
    cmd.env("SSL_CERT_FILE", "/etc/ssl/cert.pem")
        .env("CODEX_CA_CERTIFICATE", "/etc/ssl/cert.pem");
    #[cfg(windows)]
    cmd.env("PATH", r"C:\Windows\System32")
        .env("SystemRoot", r"C:\Windows")
        .env("USERPROFILE", home)
        .env("TEMP", &tmp)
        .env("TMP", &tmp);
    cmd.env("HOME", home)
        .env("CODEX_HOME", home)
        .env("TMPDIR", &tmp)
        .current_dir(inputs)
        .args(["sandbox", "-P", "judge"]);
    #[cfg(windows)]
    cmd.args(["-c", r#"windows.sandbox="elevated""#]);
    cmd.arg("--");
    Ok(cmd)
}

impl ModelBackend for Codex {
    fn validate(&self, policy: &Policy) -> Result<(), Error> {
        let count = policy
            .inputs
            .iter()
            .map(|i| {
                if matches!(i.source, crate::Source::Policy { .. }) {
                    1
                } else {
                    2
                }
            })
            .sum::<usize>();
        if count > 20 || !Path::new(BINARY).is_file() {
            return Err(Error::Unsupported);
        }
        Ok(())
    }
    fn judge(&self, request: Request<'_>) -> Result<Value, Error> {
        let policy = request.policy;
        let images = request.images;
        if !Path::new(BINARY).is_file() {
            return Err(Error::Unsupported);
        }
        let auth = subscription()?;
        let temp = workspace()?;
        let home = temp.path().join("home");
        let inputs = temp.path().join("inputs");
        fs::create_dir(&home)?;
        fs::create_dir(&inputs)?;
        let caps = &policy.model.capabilities;
        let mut domains = json!({"chatgpt.com":"allow","auth.openai.com":"allow"});
        let mut servers = Vec::new();
        for name in &caps.mcp_servers {
            let url = std::str::from_utf8(&request.assets[&format!("mcp.{name}")])
                .map_err(|_| Error::Integrity)?
                .trim();
            domains[endpoint(url)?] = json!("allow");
            servers.push(format!("mcp_servers.{name}.url={}", json!(url)));
        }
        let mut prompt = String::new();
        for name in &caps.skills {
            let text = std::str::from_utf8(&request.assets[&format!("skill.{name}")])
                .map_err(|_| Error::Integrity)?;
            prompt.push_str(&format!("Owner-approved skill {name}:\n{text}\n"));
        }
        if servers.is_empty() && !caps.web_search {
            prompt.push_str("Use no tools. ");
        }
        prompt.push_str(&request.prompt);
        fs::write(
            home.join("config.toml"),
            profile(&home, &inputs, &auth, domains)?,
        )?;
        // Never copy the login, send it on argv, or expose the rest of the real home.
        symlink(&auth, home.join("auth.json"))?;
        for (i, png) in images.iter().enumerate() {
            fs::write(inputs.join(format!("{i}.png")), png)?;
        }
        fs::write(inputs.join("response.json"), request.schema.to_string())?;
        fs::write(inputs.join("prompt"), prompt)?;
        let output = home.join("result.json");
        // Outer profile isolates the entire CLI. Inner read-only mode alone would
        // only constrain commands the model requested.
        let mut cmd = sandbox(&home, &inputs)?;
        cmd.args([
            BINARY,
            "exec",
            "--ephemeral",
            "--ignore-user-config",
            "--ignore-rules",
            "--no-read-memories",
            "--no-subagents",
            "--skip-git-repo-check",
            "--sandbox",
            "read-only",
            "--web-search",
            if caps.web_search { "live" } else { "disabled" },
            "-c",
            "approval_policy=\"never\"",
        ]);
        for server in servers {
            cmd.arg("-c").arg(server);
        }
        for feature in [
            "shell_tool",
            "shell_snapshot",
            "multi_agent",
            "multi_agent_v2",
            "apps",
            "plugins",
            "hooks",
            "image_generation",
            "view_image",
            "skill_mcp_dependency_install",
        ] {
            cmd.args(["--disable", feature]);
        }
        cmd.args([
            "--enable",
            "skip_host_skill_discovery",
            "--model",
            &policy.model.name,
            "--effort",
            &policy.model.reasoning,
            "--output-schema",
            "response.json",
        ]);
        for i in 0..images.len() {
            cmd.arg("--image").arg(format!("{i}.png"));
        }
        cmd.arg("--output-last-message")
            .arg(&output)
            .arg("-")
            .stdin(fs::File::open(inputs.join("prompt"))?)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        run(cmd, policy.model.timeout_seconds)?;
        serde_json::from_slice(&fs::read(output).map_err(|_| Error::Backend)?)
            .map_err(|_| Error::InvalidResponse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_stops_a_stalled_command() {
        #[cfg(unix)]
        let cmd = {
            let mut cmd = Command::new("/bin/sleep");
            cmd.arg("10");
            cmd
        };
        #[cfg(windows)]
        let cmd = {
            let mut cmd = Command::new("ping.exe");
            cmd.args(["-n", "10", "127.0.0.1"]).stdout(Stdio::null());
            cmd
        };
        assert!(matches!(run(cmd, 0), Err(Error::Timeout)));
    }

    #[test]
    #[ignore = "requires the pinned Codex binary and permission to create a sandbox"]
    fn sandbox_restricts_reads_and_writes() {
        let temp = workspace().unwrap();
        let home = temp.path().join("home");
        let inputs = temp.path().join("inputs");
        let auth = temp.path().join("test-auth");
        let hidden = temp.path().join("private");
        let project_file = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let unrelated = tempfile::NamedTempFile::new().unwrap();
        for dir in [&home, &inputs] {
            fs::create_dir(dir).unwrap();
        }
        for path in [&hidden, &auth, &inputs.join("0.png")] {
            fs::write(path, "fixture").unwrap();
        }
        fs::write(
            home.join("config.toml"),
            profile(&home, &inputs, &auth, json!({"chatgpt.com":"allow"})).unwrap(),
        )
        .unwrap();
        let mut cmd = sandbox(&home, &inputs).unwrap();
        #[cfg(unix)]
        cmd.args([
            "/bin/sh",
            "-c",
            r#"
          test -n "$HTTPS_PROXY" || exit 10
          cat 0.png "$1" > "$HOME/output" || exit 11
          if cat "$2" >"$HOME"/test-read 2>&1; then exit 12; fi
          if (echo changed > 0.png) 2>/dev/null; then exit 13; fi
          if (echo changed > "$1") 2>/dev/null; then exit 14; fi
          if mkdir "$HOME/skills" 2>/dev/null; then exit 15; fi
          if cat "$3" >"$HOME"/test-read 2>&1; then exit 16; fi
          if cat "$4" >"$HOME"/test-read 2>&1; then exit 17; fi
          exit 0
        "#,
            "sh",
        ])
        .arg(&auth)
        .arg(&hidden)
        .arg(&project_file)
        .arg(unrelated.path());
        #[cfg(windows)]
        {
            fs::write(
                inputs.join("check.cmd"),
                r#"@echo off
if not defined HTTPS_PROXY exit /b 10
type 0.png > "%HOME%\output" || exit /b 11
type "%~1" >> "%HOME%\output" || exit /b 12
type "%~2" > nul 2>&1 && exit /b 13
(echo changed > 0.png) && exit /b 14
(echo changed > "%~1") && exit /b 15
mkdir "%HOME%\skills" && exit /b 16
type "%~3" > nul 2>&1 && exit /b 17
type "%~4" > nul 2>&1 && exit /b 18
exit /b 0
"#,
            )
            .unwrap();
            cmd.args([r"C:\Windows\System32\cmd.exe", "/d", "/c", "check.cmd"])
                .arg(&auth)
                .arg(&hidden)
                .arg(&project_file)
                .arg(unrelated.path());
        }
        assert_eq!(cmd.status().unwrap().code(), Some(0));
        assert_eq!(fs::read(&auth).unwrap(), b"fixture");
        assert_eq!(fs::read(inputs.join("0.png")).unwrap(), b"fixture");
    }
}
