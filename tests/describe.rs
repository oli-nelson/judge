use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

fn judge(home: &Path, args: &[&str], code: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_judge"))
        .env_clear()
        .env("JUDGE_HOME", home)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn register(home: &Path, yaml: &str) -> Value {
    let project = home.join("project");
    fs::create_dir(&project).unwrap();
    let source = home.join("private-policy.yaml");
    fs::write(
        &source,
        yaml.replace("codex-cli", "openai-api").replace(
            "EVIDENCE_PATH",
            &serde_json::to_string(&home.join("private-evidence")).unwrap(),
        ),
    )
    .unwrap();
    judge(
        home,
        &[
            "policy",
            "register",
            "--file",
            source.to_str().unwrap(),
            "--project",
            project.to_str().unwrap(),
        ],
        0,
    )
}

#[test]
fn describe_is_offline_read_only_and_returns_only_published_fields() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let yaml = include_str!("../examples/frame-report.yaml")
        .replace("  - id: summary", "  - id: summary\n    public: false")
        .replace("model:\n", "  - id: hidden\n    source: {type: policy, path: secret.txt}\n    checks: {formats: [text], max_bytes: 32}\nmodel:\n")
        .replace("[budget, profile, summary]", "[hidden, budget, profile, summary]")
        .replace("confidential: false", "  - id: internal\n    inputs: [summary]\n    private: A secret rule\nconfidential: true")
        .replace("feedback: observations", "feedback: verdict_only");
    let budget = include_str!("../examples/budget.json");
    fs::write(home.join("budget.json"), budget).unwrap();
    fs::write(home.join("secret.txt"), "secret data").unwrap();
    let registered = register(home, &yaml);
    let version = registered["policy_version"].as_str().unwrap();
    fs::write(home.join("budget.json"), "changed").unwrap();
    let args = ["policy", "describe", "--policy", "frame-report"];
    let result = judge(home, &args, 0);
    assert_eq!(
        result,
        json!({
            "schema_version":1,"policy":"frame-report","policy_version":version,
            "direct_inputs":["profile","summary"],
            "inputs":[
                {"id":"budget","source":"policy","checks":{"formats":["json"],"max_bytes":4096}},
                {"id":"profile","source":"direct","checks":{"formats":["json"],"max_bytes":32768}},
                {"id":"summary","source":"direct"}
            ],
            "criteria":[
                {"id":"accuracy","inputs":["budget","profile","summary"],"requirement":"Report the scene's p95 frame time and compare it with the budget."},
                {"id":"diagnosis","inputs":["profile","summary"],"requirement":"The summary must identify the most expensive GPU pass by name and suggest one relevant investigation. Fail if it presents a suspected cause as a measured fact."}
            ]
        })
    );
    let get = |id, code| {
        judge(
            home,
            &[
                "policy",
                "describe",
                "--policy",
                "frame-report",
                "--reference",
                id,
            ],
            code,
        )
    };
    let mut expanded = result;
    expanded["reference"] = json!({"id":"budget","format":"json","text":budget});
    assert_eq!(get("budget", 0), expanded);
    let missing = get("unknown", 2);
    for id in ["hidden", "profile", "summary", "../budget", "skill.example"] {
        assert_eq!(get(id, 2), missing);
    }
    assert!(!home.join("ledger.json").exists());
    assert_eq!(
        fs::read_dir(home.join("private-evidence")).unwrap().count(),
        0
    );
    let installed = home.join("versions").join(version);
    fs::write(installed.join("budget.asset"), "changed").unwrap();
    assert_eq!(get("budget", 4)["error"]["code"], "policy_integrity_failed");
    fs::write(installed.join("budget.asset"), budget).unwrap();
    fs::write(
        installed.join("policy.yaml"),
        yaml.replace("hidden", "public"),
    )
    .unwrap();
    assert_eq!(
        judge(home, &args, 4)["error"]["code"],
        "policy_integrity_failed"
    );
}

#[test]
fn legacy_policy_exposes_only_the_required_submission_contract() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    image::RgbImage::new(512, 384)
        .save(home.join("reference.png"))
        .unwrap();
    let registration = register(home, include_str!("../examples/policy.yaml"));
    let result = judge(home, &["policy", "describe", "--policy", "example"], 0);
    assert_eq!(
        result,
        json!({
            "schema_version":1,"policy":"example","policy_version":registration["policy_version"],
            "direct_inputs":["candidate"],
            "inputs":[{"id":"candidate","source":"direct","checks":{"formats":["png","jpeg"],"max_bytes":1048576,"width":512,"height":384,"alpha":"opaque"}}],
            "criteria":[]
        })
    );
}

#[test]
fn public_images_are_independent_temporary_pngs_after_judge_exits() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let export = home.join("temporary files");
    fs::create_dir(&export).unwrap();
    let yaml = include_str!("../examples/policy.yaml")
        .replace("  - id: reference", "  - id: reference\n    public: true")
        .replace("reference.png", "original.jpg")
        .replace("formats: [png]", "formats: [jpeg]");
    let original = home.join("original.jpg");
    image::RgbImage::new(512, 384).save(&original).unwrap();
    register(home, &yaml);
    fs::write(original, "changed").unwrap();
    let describe = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_judge"))
            .env_clear()
            .env("JUDGE_HOME", home)
            .env("TMPDIR", &export)
            .env("TMP", &export)
            .env("TEMP", &export)
            .args(["policy", "describe", "--policy", "example"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    describe(&[]);
    assert_eq!(fs::read_dir(&export).unwrap().count(), 0);
    let response: Value = serde_json::from_str(&describe(&["--reference", "reference"])).unwrap();
    let image = &response["reference"];
    assert_eq!(image["format"], "png");
    assert!(image.get("base64").is_none());
    assert!(image["instruction"].as_str().unwrap().contains("viewer"));
    let path = Path::new(image["path"].as_str().unwrap());
    assert!(path.is_absolute() && path.starts_with(&export));
    let bytes = fs::read(path).unwrap();
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
    }
    fs::write(path, "modified copy").unwrap();
    let pretty = describe(&["--reference", "reference", "--pretty"]);
    let second = pretty
        .lines()
        .map(str::trim)
        .find(|s| s.ends_with(".png"))
        .unwrap();
    assert_ne!(path, Path::new(second));
    assert_eq!(fs::read(second).unwrap(), bytes);
    assert!(!home.join("ledger.json").exists());
}
