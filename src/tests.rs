use super::*;
use image::RgbImage;
use std::fs;
use tempfile::TempDir;

struct Stub;
impl ModelBackend for Stub {
    fn judge(&self, request: Request) -> Result<Value, Error> {
        let images = request.images;
        assert_ne!(images[0], images[1]);
        Ok(json!(Response {
            criteria: vec![
                decision("color", Verdict::Fail),
                decision("shape", Verdict::Pass),
            ],
        }))
    }
}
fn decision(id: &str, verdict: Verdict) -> Decision {
    Decision {
        id: id.into(),
        verdict,
        observation: "private test phrase".into(),
    }
}

fn setup(confidential: bool) -> (TempDir, String) {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("policies/example");
    fs::create_dir_all(&dir).unwrap();
    let mut yaml = include_str!("../examples/policy.yaml")
        .replace(
            "EVIDENCE_PATH",
            &serde_json::to_string(&temp.path().join("runs")).unwrap(),
        )
        .replace("max_runs: 20", "max_runs: 1");
    if confidential {
        yaml = yaml
            .replace("confidential: false", "confidential: true")
            .replace("feedback: observations", "feedback: verdict_only");
    }
    fs::write(dir.join("policy.yaml"), yaml).unwrap();
    RgbImage::new(512, 384)
        .save(dir.join("reference.png"))
        .unwrap();
    let project = temp.path().join("project");
    fs::create_dir(&project).unwrap();
    registry::register(
        temp.path(),
        &dir.join("policy.yaml"),
        &project,
        false,
        &Stub,
    )
    .unwrap();
    let candidate = temp.path().join("candidate.png");
    RgbImage::from_pixel(512, 384, image::Rgb([255, 0, 0]))
        .save(&candidate)
        .unwrap();
    (temp, format!("candidate={}", candidate.display()))
}

#[test]
fn feedback_filter_preserves_private_record_and_policy_hash() {
    let (dir, input) = setup(true);
    let (code, public) =
        evaluate(dir.path(), "example", std::slice::from_ref(&input), &Stub).unwrap();
    assert_eq!(code, 0);
    assert_eq!(public["verdict"], "fail");
    assert!(public.get("criteria").is_none() && public.get("checks").is_none());
    assert!(!public.to_string().contains("private test phrase"));
    let run = dir
        .path()
        .join("runs")
        .join(public["policy_version"].as_str().unwrap())
        .join(public["run_id"].as_str().unwrap());
    let record: Value =
        serde_json::from_slice(&fs::read(run.join("record.json")).unwrap()).unwrap();
    assert_eq!(
        record["policy_sha256"],
        hash(&fs::read(run.join("policy.yaml")).unwrap())
    );
    assert_eq!(
        record["result"]["criteria"][0]["observation"],
        "private test phrase"
    );
    assert!(matches!(
        evaluate(dir.path(), "example", std::slice::from_ref(&input), &Stub),
        Err(Error::Budget)
    ));
}

#[test]
fn invalid_inputs_never_call_the_model() {
    let (dir, input) = setup(false);
    assert!(matches!(
        evaluate(
            dir.path(),
            "../example",
            std::slice::from_ref(&input),
            &Stub
        ),
        Err(Error::Args)
    ));
    assert!(matches!(
        evaluate(dir.path(), "example", &["reference=x".into()], &Stub),
        Err(Error::Args)
    ));
    RgbImage::new(1, 1)
        .save(dir.path().join("candidate.png"))
        .unwrap();
    let (code, result) =
        evaluate(dir.path(), "example", std::slice::from_ref(&input), &Stub).unwrap();
    assert_eq!(code, 0);
    assert_eq!(result["checks"], "fail");
    assert_eq!(result["violations"][0]["check"], "dimensions");
    assert!(result.get("criteria").is_none());
}

#[test]
fn invalid_policy_and_tool_grants_rejected() {
    let s = include_str!("../examples/policy.yaml").replace("EVIDENCE_PATH", "/tmp/evidence");
    for cfg in [
        s.replace("confidential: false", "confidential: true"),
        s.replace(
            "  reasoning: low",
            "  reasoning: low\n  capabilities: {web_search: true}",
        ),
        s.replace("codex-cli", "other"),
        s.replace("id: shape", "id: color"),
    ] {
        assert!(
            serde_yaml::from_str::<Policy>(&cfg)
                .unwrap()
                .validate()
                .is_err()
        );
    }
}

#[test]
fn validate_each_criterion_once_and_prioritize_failures() {
    use Verdict::*;
    let p: Policy = serde_yaml::from_str(include_str!("../examples/policy.yaml")).unwrap();
    for (a, b, expected) in [
        (Pass, Pass, Pass),
        (Pass, Inconclusive, Inconclusive),
        (Inconclusive, Fail, Fail),
        (Fail, Inconclusive, Fail),
    ] {
        let r = Response {
            criteria: vec![decision("color", a), decision("shape", b)],
        };
        assert_eq!(r.verdict(&p).unwrap(), expected);
    }
    let duplicate = Response {
        criteria: vec![decision("shape", Pass), decision("shape", Pass)],
    };
    assert!(duplicate.verdict(&p).is_err());
    let mut missing = Response {
        criteria: vec![decision("shape", Pass)],
    };
    assert!(missing.verdict(&p).is_err());
    missing.criteria.push(Decision {
        id: "color".into(),
        verdict: Fail,
        observation: String::new(),
    });
    assert!(missing.verdict(&p).is_err());
}

#[test]
fn concurrent_budget() {
    let (dir, _) = setup(false);
    let mut installed = registry::load(dir.path(), "example", &Stub).unwrap();
    installed.policy.max_runs = 2;
    std::thread::scope(|s| {
        let jobs: Vec<_> = (0..8)
            .map(|_| s.spawn(|| evidence::reserve(&installed)))
            .collect();
        assert_eq!(
            jobs.into_iter()
                .map(|j| j.join().unwrap())
                .filter(Result::is_ok)
                .count(),
            2
        );
    })
}

#[test]
fn image_checks_use_bytes_and_normalize_to_png() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("renamed.png");
    let policy: Policy = serde_yaml::from_str(include_str!("../examples/policy.yaml")).unwrap();
    let [reference, mut candidate]: [policy::Input; 2] = policy.inputs.try_into().ok().unwrap();
    RgbImage::new(512, 384)
        .save_with_format(&path, image::ImageFormat::Jpeg)
        .unwrap();
    assert_eq!(
        inputs::snapshot(&path, &reference.checks).err(),
        Some("format")
    );
    let snap = inputs::snapshot(&path, &candidate.checks).unwrap();
    assert_eq!(
        image::guess_format(&snap.png).unwrap(),
        image::ImageFormat::Png
    );
    image::RgbaImage::new(512, 384).save(&path).unwrap();
    assert_eq!(
        inputs::snapshot(&path, &candidate.checks).err(),
        Some("alpha")
    );
    candidate.checks.max_bytes = 16;
    assert_eq!(
        inputs::snapshot(&path, &candidate.checks).err(),
        Some("max_bytes")
    );
}

#[test]
fn backend_error_is_recorded_without_a_verdict() {
    struct BadResponse;
    impl ModelBackend for BadResponse {
        fn judge(&self, _: Request) -> Result<Value, Error> {
            Ok(json!(Response { criteria: vec![] }))
        }
    }
    let (dir, input) = setup(true);
    let (status, result) = evaluate(
        dir.path(),
        "example",
        std::slice::from_ref(&input),
        &BadResponse,
    )
    .unwrap();
    assert_eq!(status, 4);
    assert_eq!(result["error"]["code"], "invalid_response");
    assert!(result.get("verdict").is_none());
    let version = fs::read_dir(dir.path().join("runs"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let path = version
        .join(result["run_id"].as_str().unwrap())
        .join("record.json");
    let record: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(record["result"]["error"], result["error"]);
}

#[test]
fn multi_file_binding_is_order_independent_and_scoped() {
    let (dir, input) = setup(false);
    let source = dir.path().join("policies/example/policy.yaml");
    let policy=fs::read_to_string(&source).unwrap()
        .replace("model:\n","  - id: alternate\n    source: {type: direct}\n    checks: {formats: [png], max_bytes: 1048576, width: 512, height: 384, alpha: opaque}\nmodel:\n")
        .replace("id: shape\n    inputs: [reference, candidate]","id: shape\n    inputs: [reference, alternate]");
    fs::write(&source, policy).unwrap();
    let project = dir.path().join("project");
    assert!(matches!(
        registry::register(dir.path(), &source, &project, false, &Stub),
        Err(Error::Conflict)
    ));
    registry::register(dir.path(), &source, &project, true, &Stub).unwrap();
    let alt = format!(
        "alternate={}",
        dir.path().join("policies/example/reference.png").display()
    );
    struct Ordered;
    impl ModelBackend for Ordered {
        fn judge(&self, r: Request) -> Result<Value, Error> {
            assert_eq!(r.images.len(), 3);
            assert_eq!(r.images[0], r.images[2]);
            assert_ne!(r.images[0], r.images[1]);
            assert!(r.prompt.contains(r#""inputs":["reference","alternate"]"#));
            assert!(!r.prompt.contains("candidate.png"));
            Stub.judge(r)
        }
    }
    for args in [
        vec![input.clone()],
        vec![input.clone(), input.clone()],
        vec![input.clone(), alt.clone(), "extra=x".into()],
    ] {
        assert!(matches!(
            evaluate(dir.path(), "example", &args, &Ordered),
            Err(Error::Args)
        ));
    }
    assert_eq!(
        evaluate(dir.path(), "example", &[alt, input], &Ordered)
            .unwrap()
            .0,
        0
    );
}

#[test]
fn detect_changes_in_original_installed_and_saved_files() {
    let (dir, input) = setup(false);
    let home = dir.path();
    let original = home.join("policies/example/policy.yaml");
    let (_, run) = evaluate(home, "example", &[input], &Stub).unwrap();
    let id = run["run_id"].as_str().unwrap();
    let version = run["policy_version"].as_str().unwrap();
    let saved = home.join("runs").join(version).join(id);
    assert_eq!(evidence::verify(home, id, Some(&original)).unwrap().0, 0);
    fs::write(&original, "# new source").unwrap();
    assert_eq!(evidence::verify(home, id, Some(&original)).unwrap().0, 4);
    for filename in [
        "policy.yaml",
        "manifest.json",
        "candidate.png",
        "reference.png",
        "record.json",
    ] {
        let file = saved.join(filename);
        let before = fs::read(&file).unwrap();
        fs::write(&file, "modified").unwrap();
        assert_eq!(evidence::verify(home, id, None).unwrap().0, 4);
        fs::write(file, before).unwrap();
    }
    for filename in ["policy.yaml", "manifest.json", "reference.asset"] {
        let file = home.join("versions").join(version).join(filename);
        let before = fs::read(&file).unwrap();
        fs::write(&file, "modified").unwrap();
        assert!(matches!(
            registry::load(home, "example", &Stub),
            Err(Error::Integrity)
        ));
        fs::write(file, before).unwrap();
    }
    assert_eq!(evidence::verify(home, id, None).unwrap().0, 0);
}

#[test]
fn recovery_skips_live_runs_and_never_promotes_orphans() {
    let (dir, _) = setup(false);
    let home = dir.path();
    let mut installed = registry::load(home, "example", &Stub).unwrap();
    installed.policy.max_runs = 3;
    let live = evidence::reserve(&installed).unwrap();
    let early = evidence::reserve(&installed).unwrap().id.clone();
    let late = evidence::reserve(&installed).unwrap();
    late.prepare(&installed).unwrap();
    fs::write(late.path().join("record.json"), "{}").unwrap();
    let orphan = late.id.clone();
    drop(late);
    for id in [&early, &orphan] {
        let (exit, result) = evidence::verify(home, id, None).unwrap();
        assert_eq!(exit, 4);
        assert_eq!(result["state"], "interrupted");
    }
    assert_eq!(
        evidence::verify(home, &live.id, None).unwrap().1["state"],
        "pending"
    );
    assert!(matches!(evidence::reserve(&installed), Err(Error::Budget)));
}

#[test]
fn storage_failure_never_publishes_a_verdict() {
    let (dir, input) = setup(false);
    let home = dir.path();
    fs::rename(home.join("runs"), home.join("unavailable")).unwrap();
    fs::write(home.join("runs"), "no directory").unwrap();
    let (exit, result) = evaluate(home, "example", &[input], &Stub).unwrap();
    assert_eq!(exit, 4);
    assert_eq!(result["error"]["code"], "evidence_write_failed");
    assert!(result.get("verdict").is_none());
    assert_eq!(
        evidence::verify(home, result["run_id"].as_str().unwrap(), None)
            .unwrap()
            .1["state"],
        "failed"
    );
}
