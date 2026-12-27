use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn install(root: &Path, args: &[&str], exit: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_judge"))
        .env_clear()
        .env(
            "HOME",
            root.join(if cfg!(windows) { "other-home" } else { "user" }),
        )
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
    assert!(!root.join("user/.claude").exists());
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
    let result = install(root, &["judge-submit", "--scope", "project"], 0);
    assert_eq!(result["skills"].as_array().unwrap().len(), 2);
    let project = root.join(".agents/skills");
    let claude = root.join(".claude/skills");
    assert_eq!(
        fs::read_to_string(claude.join("judge-submit/SKILL.md")).unwrap(),
        submit
    );
    assert!(!claude.join("judge-policy").exists());
    assert!(!root.join("user/.claude").exists());
    assert!(project.join("judge-submit/SKILL.md").is_file());
    assert!(!project.join("judge-policy").exists());
    assert!(!root.join("user/.judge").exists());
    let file = project.join("judge-submit/SKILL.md");
    fs::write(&file, "custom").unwrap();
    assert_eq!(
        fs::read_to_string(claude.join("judge-submit/SKILL.md")).unwrap(),
        submit
    );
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
fn user_install_adds_independent_claude_copies_when_available() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project with spaces");
    fs::create_dir(&root).unwrap();
    install(&root, &[], 0);
    let home = root.join("user");
    fs::create_dir(home.join(".claude")).unwrap();
    let result = install(&root, &["--scope", "user"], 0);
    let copies = result["skills"].as_array().unwrap();
    assert_eq!(copies.len(), 4);
    for (client, status) in [(".agents", "unchanged"), (".claude", "installed")] {
        let skills = home.join(client).join("skills");
        for name in ["judge-policy", "judge-submit"] {
            let dir = skills.join(name);
            assert!(copies.iter().any(|copy| copy["name"] == name
                && copy["status"] == status
                && copy["destination"] == dir.to_str().unwrap()));
            assert!(fs::symlink_metadata(&dir).unwrap().is_dir());
        }
    }
    for file in [
        "judge-policy/SKILL.md",
        "judge-policy/references/example.yaml",
        "judge-policy/references/policy.schema.json",
        "judge-submit/SKILL.md",
    ] {
        let copy = home.join(".claude/skills").join(file);
        assert!(fs::symlink_metadata(&copy).unwrap().is_file());
        assert_eq!(
            fs::read(copy).unwrap(),
            fs::read(home.join(".agents/skills").join(file)).unwrap()
        );
    }
    assert!(
        install(&root, &[], 0)["skills"]
            .as_array()
            .unwrap()
            .iter()
            .all(|copy| copy["status"] == "unchanged")
    );
    assert!(!root.join(".claude").exists());
}

#[test]
fn claude_conflicts_are_checked_before_writing_either_destination() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let dir = root.join(".claude/skills/judge-submit");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("SKILL.md"), "edited").unwrap();
    fs::write(dir.join("notes"), "keep").unwrap();
    assert_eq!(
        install(root, &["--scope", "project"], 2)["error"]["code"],
        "skill_conflict"
    );
    assert!(!root.join(".agents").exists());
    assert!(!root.join(".claude/skills/judge-policy").exists());
    let result = install(root, &["judge-submit", "--scope", "project", "--force"], 0);
    assert_eq!(result["skills"][0]["status"], "installed");
    assert_eq!(result["skills"][1]["status"], "updated");
    assert_eq!(fs::read_to_string(dir.join("notes")).unwrap(), "keep");
    assert_eq!(
        fs::read(dir.join("SKILL.md")).unwrap(),
        include_bytes!("../skills/judge-submit/SKILL.md")
    );
}

#[test]
fn reject_redirected_destinations_even_with_force() {
    for target in [
        ".agents",
        ".agents/skills/judge-policy/references",
        ".agents/skills/judge-policy/SKILL.md",
        ".claude",
        ".claude/skills/judge-policy/references",
        ".claude/skills/judge-policy/SKILL.md",
        "user/.claude",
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
        let scope = if target.starts_with("user/") {
            "user"
        } else {
            "project"
        };
        install(
            temp.path(),
            &["judge-policy", "--scope", scope, "--force"],
            2,
        );
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        if target.contains(".claude") {
            assert!(!temp.path().join(".agents").exists());
            assert!(!temp.path().join("user/.agents").exists());
        }
    }
}
