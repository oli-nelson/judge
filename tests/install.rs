use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn install(root: &Path, args: &[&str], exit: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_judge"))
        .env_clear()
        .env("HOME", root.join("user"))
        .env("USERPROFILE", root.join("user"))
        .current_dir(root)
        .args(["skills", "install"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(exit), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn install_offline_under_both_scopes() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let result = install(root, &[], 0);
    assert_eq!(result["skills"].as_array().unwrap().len(), 2);
    assert_eq!(result["skills"][0]["status"], "installed");
    let user = root.join("user/.agents/skills");
    let author = user.join("judge-policy/references");
    let schema: Value =
        serde_json::from_slice(&fs::read(author.join("policy.schema.json")).unwrap()).unwrap();
    assert_eq!(schema["properties"]["schema_version"]["const"], 1);
    assert!(author.join("example.yaml").is_file());
    let submit = fs::read_to_string(user.join("judge-submit/SKILL.md")).unwrap();
    assert!(submit.contains("judge integrity"));
    assert!(submit.contains("judge policy describe"));
    assert!(submit.contains("reference.path"));
    assert_eq!(install(root, &[], 0)["skills"][1]["status"], "unchanged");
    install(root, &["judge-submit", "--scope", "project"], 0);
    let project = root.join(".agents/skills");
    assert!(project.join("judge-submit/SKILL.md").is_file());
    assert!(!project.join("judge-policy").exists());
    assert!(!root.join("user/.judge").exists());
    let file = project.join("judge-submit/SKILL.md");
    fs::write(&file, "custom").unwrap();
    let extra = project.join("judge-submit/notes");
    fs::write(&extra, "keep").unwrap();
    assert_eq!(
        install(root, &["--scope", "project"], 2)["error"]["code"],
        "skill_conflict"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "custom");
    assert!(!project.join("judge-policy").exists());
    let result = install(root, &["--scope", "project", "--force"], 0);
    assert_eq!(result["skills"][1]["status"], "updated");
    assert_eq!(fs::read_to_string(&extra).unwrap(), "keep");
    assert_eq!(
        fs::read(&file).unwrap(),
        fs::read(user.join("judge-submit/SKILL.md")).unwrap()
    );
}

#[test]
fn reject_redirected_destinations_even_with_force() {
    for target in [
        ".agents",
        ".agents/skills/judge-policy/references",
        ".agents/skills/judge-policy/SKILL.md",
    ] {
        let temp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let link = temp.path().join(target);
        let parent = link.parent().unwrap();
        fs::create_dir_all(parent).unwrap();
        // Pass only the leaf name so mklink cannot parse "/skills" as a switch.
        #[cfg(windows)]
        assert!(
            Command::new("cmd.exe")
                .current_dir(parent)
                .args(["/d", "/c", "mklink", "/J"])
                .arg(link.file_name().unwrap())
                .arg(outside.path())
                .status()
                .unwrap()
                .success()
        );
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), link).unwrap();
        install(
            temp.path(),
            &["judge-policy", "--scope", "project", "--force"],
            2,
        );
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }
}
