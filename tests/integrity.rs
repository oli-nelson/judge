use std::process::Command;

#[test]
fn integrity_prints_plain_text_without_a_registry() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("uninitialized");
    let output = Command::new(env!("CARGO_BIN_EXE_judge"))
        .env_clear()
        .env("JUDGE_HOME", &home)
        .current_dir(root.path())
        .arg("integrity")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert!(!home.exists());
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text, include_str!("../src/integrity.txt"));
    assert!(text.contains("SHA-256"));
    assert!(text.contains("run ID"));
}
