use crate::{
    Error, codex,
    inputs::{self, Snapshot},
    policy::Input,
    registry::Installed,
};
use serde_json::json;
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    process::Stdio,
};

// Only the approved program and fixed arguments come from the owner. Never
// execute a program selected from the submitted project or the caller's PATH.
pub fn collect(
    installed: &Installed,
    input: &Input,
    argv: &[String],
    timeout: u64,
) -> Result<Result<Snapshot, &'static str>, Error> {
    let root = tempfile::tempdir_in("/private/tmp")?;
    let home = root.path().join("home");
    let policy = root.path().join("policy");
    let out = root.path().join("out");
    for d in [&home, &policy, &out] {
        fs::create_dir(d)?
    }
    let program = policy.join("capture");
    fs::write(&program, &installed.assets[&input.id])?;
    fs::set_permissions(&program, fs::Permissions::from_mode(0o500))?;
    let project = &installed.assignment.project;
    if project.canonicalize().map_err(|_| Error::Capture)? != *project {
        return Err(Error::Capture);
    }
    let output = out.join("output.png");
    let mut access = json!({":minimal":"read",":slash_tmp":"deny"});
    for (path, mode) in [(project, "read"), (&policy, "read"), (&out, "write")] {
        access[path.to_str().ok_or(Error::Capture)?] = json!(mode);
    }
    let config = toml::to_string(
        &json!({"permissions":{"judge":{"filesystem":access,"network":{"enabled":false}}}}),
    )
    .map_err(|_| Error::Capture)?;
    fs::write(home.join("config.toml"), config)?;
    let mut cmd = codex::sandbox(&home, &policy);
    cmd.arg(&program)
        .args(&argv[1..])
        .env("JUDGE_PROJECT", project)
        .env("JUDGE_OUTPUT", &output)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    codex::run(&mut cmd, timeout).map_err(|e| {
        if matches!(e, Error::Timeout) {
            Error::CaptureTimeout
        } else {
            Error::Capture
        }
    })?;
    let meta = output.symlink_metadata().map_err(|_| Error::Capture)?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err(Error::Capture);
    }
    match inputs::snapshot(&output, &input.checks) {
        Err("unavailable") => Err(Error::Capture),
        result => Ok(result),
    }
}
