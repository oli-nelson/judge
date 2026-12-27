use crate::{
    Error, codex,
    inputs::{self, Snapshot},
    policy::Input,
    registry::Installed,
};
use serde_json::json;
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::{fs, process::Stdio};

// Only the approved program and fixed arguments come from the owner. Never
// execute a program selected from the submitted project or the caller's PATH.
pub fn collect(
    installed: &Installed,
    input: &Input,
    argv: &[String],
    timeout: u64,
) -> Result<Result<Snapshot, &'static str>, Error> {
    let root = codex::workspace()?;
    let home = root.path().join("home");
    let policy = root.path().join("policy");
    let out = root.path().join("out");
    for d in [&home, &policy, &out] {
        fs::create_dir(d)?
    }
    let program = policy.join(format!("capture{}", std::env::consts::EXE_SUFFIX));
    fs::write(&program, &installed.assets[&input.id])?;
    #[cfg(unix)]
    fs::set_permissions(&program, fs::Permissions::from_mode(0o500))?;
    let project = &installed.assignment.project;
    if project.canonicalize().map_err(|_| Error::Capture)? != *project {
        return Err(Error::Capture);
    }
    let output = out.join(format!("output.{}", input.checks.extension()));
    let mut access = codex::access_rules();
    for (path, mode) in [(project, "read"), (&policy, "read"), (&out, "write")] {
        access[path.to_str().ok_or(Error::Capture)?] = json!(mode);
    }
    let config = toml::to_string(
        &json!({"permissions":{"judge":{"filesystem":access,"network":{"enabled":false}}}}),
    )
    .map_err(|_| Error::Capture)?;
    fs::write(home.join("config.toml"), config)?;
    let mut cmd = codex::sandbox(&home, &policy)?;
    cmd.arg(&program)
        .args(&argv[1..])
        .env("JUDGE_PROJECT", project)
        .env("JUDGE_OUTPUT", &output)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    codex::run(cmd, timeout).map_err(|e| {
        if matches!(e, Error::Timeout) {
            Error::CaptureTimeout
        } else {
            Error::Capture
        }
    })?;
    let meta = output.symlink_metadata().map_err(|_| Error::Capture)?;
    if !meta.is_file() {
        return Err(Error::Capture);
    }
    #[cfg(unix)]
    if meta.nlink() != 1 {
        return Err(Error::Capture);
    }
    #[cfg(windows)]
    if crate::windows::reparse_point(&meta)
        || !crate::windows::single_link(&fs::File::open(&output).map_err(|_| Error::Capture)?)
    {
        return Err(Error::Capture);
    }
    match inputs::snapshot(&output, &input.checks) {
        Err("unavailable") => Err(Error::Capture),
        result => Ok(result),
    }
}
