use crate::{Error, ModelBackend, Request, policy::Policy};
use nix::{
    sys::signal::{Signal, killpg},
    unistd::Pid,
};
use serde_json::{Value, json};
use std::{
    env, fs,
    os::unix::{fs::symlink, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub struct Codex;
pub const VERSION: &str = "0.180.0";
const BINARY: &str = "/opt/homebrew/Caskroom/codex/0.180.0/bin/codex";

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
    let mut access = json!({":minimal":"read",":slash_tmp":"deny"});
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

pub fn run(cmd: &mut Command, seconds: u64) -> Result<(), Error> {
    let mut child = cmd
        .process_group(0)
        .spawn()
        .map_err(|_| Error::Unsupported)?;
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
                let _ = killpg(Pid::from_raw(child.id() as i32), Signal::SIGKILL);
                let _ = child.wait();
                return Err(if result.is_err() {
                    Error::Backend
                } else {
                    Error::Timeout
                });
            }
        }
    }
}

pub fn sandbox(home: &Path, inputs: &Path) -> Command {
    let mut cmd = Command::new(BINARY);
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("SSL_CERT_FILE", "/etc/ssl/cert.pem")
        .env("CODEX_CA_CERTIFICATE", "/etc/ssl/cert.pem")
        .env("HOME", home)
        .env("CODEX_HOME", home)
        .env("TMPDIR", home)
        .current_dir(inputs)
        .args(["sandbox", "-P", "judge", "--"]);
    cmd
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
        if count > 20 || !cfg!(target_os = "macos") || !Path::new(BINARY).is_file() {
            return Err(Error::Unsupported);
        }
        Ok(())
    }
    fn judge(&self, request: Request<'_>) -> Result<Value, Error> {
        let policy = request.policy;
        let images = request.images;
        if !cfg!(target_os = "macos") || !Path::new(BINARY).is_file() {
            return Err(Error::Unsupported);
        }
        let auth = subscription()?;
        let temp = tempfile::Builder::new()
            .prefix("judge-")
            .tempdir_in("/private/tmp")?;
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
        let mut cmd = sandbox(&home, &inputs);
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
        run(&mut cmd, policy.model.timeout_seconds)?;
        serde_json::from_slice(&fs::read(output).map_err(|_| Error::Backend)?)
            .map_err(|_| Error::InvalidResponse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_stops_a_stalled_command() {
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("10");
        assert!(matches!(run(&mut cmd, 0), Err(Error::Timeout)));
    }

    #[test]
    #[ignore = "requires macOS, the pinned Codex binary and permission to create a sandbox"]
    fn sandbox_restricts_reads_and_writes() {
        let temp = tempfile::tempdir_in("/private/tmp").unwrap();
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
        let mut cmd = sandbox(&home, &inputs);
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
        assert_eq!(cmd.status().unwrap().code(), Some(0));
    }
}
