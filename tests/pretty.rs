use std::{fs, path::Path, process::Command};

fn judge(home: &Path, args: &[&str], code: i32) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_judge"))
        .env_clear()
        .env("JUDGE_HOME", home)
        .current_dir(home)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stderr.is_empty());
    let body = String::from_utf8(output.stdout).unwrap();
    assert!(!body.contains("schema_version"));
    assert!(!body.contains('\x1b'));
    assert!(serde_json::from_str::<serde_json::Value>(&body).is_err());
    body
}

#[test]
fn pretty_prints_public_fields_and_preserves_verdict_and_error_exits() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    fs::create_dir(home.join("project")).unwrap();
    fs::write(
        home.join("budget.json"),
        include_str!("../examples/budget.json"),
    )
    .unwrap();
    fs::write(home.join("summary.md"), "A summary").unwrap();
    let policy = include_str!("../examples/frame-report.yaml")
        .replace("codex-cli", "openai-api")
        .replace(
            "EVIDENCE_PATH",
            &serde_json::to_string(&home.join("runs")).unwrap(),
        );
    let register = [
        "--pretty",
        "policy",
        "register",
        "--file",
        "policy.yaml",
        "--project",
        "project",
        "--replace",
    ];
    fs::write(home.join("policy.yaml"), &policy).unwrap();
    assert!(judge(home, &register, 0).starts_with("✓ Registered  ·  frame-report"));
    let description = judge(
        home,
        &[
            "policy",
            "describe",
            "--policy",
            "frame-report",
            "--reference",
            "budget",
            "--pretty",
        ],
        0,
    );
    assert!(description.contains("Files to submit\n  profile  JSON  ·  up to 32 KiB"));
    assert!(description.contains("Reference files\n  budget  JSON  ·  up to 4 KiB"));
    assert!(description.contains("Public criteria\n  1. accuracy  ·  budget, profile, summary"));
    assert!(description.contains("Report the scene"));
    assert!(!description.contains("The summary must name"));
    assert!(description.contains("max_p95_frame_ms  16.67"));
    assert!(!description.contains('{'));

    let eval = [
        "evaluate",
        "--pretty",
        "--policy",
        "frame-report",
        "--input",
        "profile=summary.md",
        "--input",
        "summary=summary.md",
    ];
    let result = judge(home, &eval, 0);
    assert!(result.starts_with("✗ FAIL  ·  frame-report"));
    assert!(result.contains("Provide one valid JSON value."));
    let run = result
        .lines()
        .find_map(|line| line.strip_prefix("Run ID"))
        .unwrap()
        .trim();
    let verify = [
        "evidence",
        "verify",
        "--run",
        run,
        "--policy-file",
        "policy.yaml",
        "--pretty",
    ];
    assert!(judge(home, &verify, 0).contains("Evidence verified"));
    fs::write(
        home.join("policy.yaml"),
        policy.replace("feedback: observations", "feedback: verdict_only"),
    )
    .unwrap();
    let mismatch = judge(home, &verify, 4);
    assert!(mismatch.contains("original_policy"));
    assert!(mismatch.contains("evidence_integrity_failed"));
    judge(home, &register, 0);
    let restricted = judge(home, &eval, 0);
    assert!(restricted.starts_with("✗ FAIL  ·  frame-report"));
    assert!(!restricted.contains("profile"));
    assert!(!restricted.contains("Checks"));
}

#[test]
fn pretty_handles_parse_errors_and_nested_commands() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let error = judge(home, &["evaluate", "--input", "secret", "--pretty"], 2);
    assert!(error.starts_with("✗ ERROR  ·  invalid_request"));
    assert!(!error.contains("secret"));
    let skills = judge(
        home,
        &["skills", "--pretty", "install", "--scope", "project"],
        0,
    );
    assert!(skills.contains("judge-policy"));
    assert!(skills.contains("judge-submit"));
    assert_eq!(
        judge(home, &["--pretty", "integrity"], 0),
        include_str!("../src/integrity.txt")
    );
}
