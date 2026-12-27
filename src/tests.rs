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

pub(crate) fn setup(confidential: bool) -> (TempDir, String) {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("policies/example");
    fs::create_dir_all(&dir).unwrap();
    let mut yaml = include_str!("../examples/policy.yaml").replace(
        "EVIDENCE_PATH",
        &serde_json::to_string(&temp.path().join("runs")).unwrap(),
    );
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
    let s = include_str!("../examples/policy.yaml").replace(
        "EVIDENCE_PATH",
        &serde_json::to_string(&env::temp_dir()).unwrap(),
    );
    for cfg in [
        s.replace("confidential: false", "confidential: true"),
        s.replace(
            "  reasoning: low",
            "  reasoning: low\n  capabilities: {web_search: true}",
        )
        .replace(
            "confidential: false\nfeedback: observations",
            "confidential: true\nfeedback: verdict_only",
        ),
        s.replace("codex-cli", "other"),
        s.replace("id: shape", "id: color"),
    ] {
        assert!(
            serde_yaml::from_str::<Policy>(&cfg)
                .map_err(|_| Error::Policy)
                .and_then(|p| p.validate())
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
fn concurrent_runs_all_get_distinct_ledger_entries() {
    let (dir, _) = setup(false);
    let installed = registry::load(dir.path(), "example", &Stub).unwrap();
    let runs = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..8)
            .map(|_| s.spawn(|| evidence::reserve(&installed)))
            .collect();
        jobs.into_iter()
            .map(|j| j.join().unwrap().unwrap())
            .collect::<Vec<_>>()
    });
    let ledger: Value =
        serde_json::from_slice(&fs::read(dir.path().join("ledger.json")).unwrap()).unwrap();
    assert_eq!(ledger.as_object().unwrap().len(), runs.len());
    for run in &runs {
        assert_eq!(ledger[&run.id]["state"], "pending");
    }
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
        image::guess_format(&snap.bytes).unwrap(),
        image::ImageFormat::Png
    );
    image::RgbaImage::new(512, 384).save(&path).unwrap();
    assert_eq!(
        inputs::snapshot(&path, &candidate.checks).err(),
        Some("alpha")
    );
    let policy::Checks::Image { max_bytes, .. } = &mut candidate.checks else {
        unreachable!()
    };
    *max_bytes = 16;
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
            assert!(
                r.instructions
                    .contains(r#""inputs":["reference","alternate"]"#)
            );
            assert!(!r.user_input.contains("candidate.png"));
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
    let installed = registry::load(home, "example", &Stub).unwrap();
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
    let next = evidence::reserve(&installed).unwrap();
    assert_ne!(next.id, live.id);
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

fn edit_policy(dir: &Path, change: impl FnOnce(String) -> String) -> Result<Value, Error> {
    let file = dir.join("policies/example/policy.yaml");
    fs::write(&file, change(fs::read_to_string(&file)?))?;
    registry::register(dir, &file, &dir.join("project"), true, &Stub)
}

#[test]
fn compare_saved_candidates_and_detect_corrupt_dependencies() {
    struct Model;
    impl ModelBackend for Model {
        fn judge(&self, r: Request) -> Result<Value, Error> {
            if r.images.len() == 2 {
                return Stub.judge(r);
            }
            assert_eq!(r.images.len(), 3);
            assert!(!r.user_input.contains("run_"));
            assert!(!r.instructions.contains("run_"));
            let red = image::load_from_memory(r.images[1])
                .unwrap()
                .to_rgb8()
                .get_pixel(0, 0)[0]
                == 255;
            let obs = if red {
                json!({"A":"red","B":"green"})
            } else {
                json!({"A":"green","B":"red"})
            };
            Ok(
                json!({"criteria":[{"criterion":"shape","winner":"tie","observations":obs},
                {"criterion":"color","winner":if red{"A"}else{"B"},"observations":obs}]}),
            )
        }
    }
    let (dir, input) = setup(false);
    let home = dir.path();
    let evaluate_once = || {
        evaluate(home, "example", std::slice::from_ref(&input), &Model)
            .unwrap()
            .1
    };
    let left = evaluate_once();
    let l = left["run_id"].as_str().unwrap();
    let candidate = home.join("candidate.png");
    RgbImage::from_pixel(512, 384, image::Rgb([0, 255, 0]))
        .save(&candidate)
        .unwrap();
    let right = evaluate_once();
    let r = right["run_id"].as_str().unwrap();
    fs::write(&candidate, "no longer an image").unwrap();
    let result = compare::compare(home, "example", l, r, &Model).unwrap().1;
    assert_eq!(result["verdict"], "left");
    assert_eq!(result["observations"]["left"], "red");
    let id = result["run_id"].as_str().unwrap();
    assert!(matches!(
        compare::compare(home, "example", id, r, &Model),
        Err(Error::Args)
    ));
    assert_eq!(evidence::verify(home, id, None).unwrap().0, 0);
    let path = home
        .join("runs")
        .join(left["policy_version"].as_str().unwrap())
        .join(l);
    fs::write(path.join("candidate.png"), "changed").unwrap();
    assert_eq!(evidence::verify(home, id, None).unwrap().0, 4);
    assert!(matches!(
        compare::compare(home, "example", l, r, &Model),
        Err(Error::Corrupt)
    ));
    edit_policy(home, |s| s + "\n# next version\n").unwrap();
    assert!(matches!(
        compare::compare(home, "example", l, r, &Model),
        Err(Error::Args)
    ));
}

#[test]
fn legacy_limit_does_not_block_evaluations_or_confidential_comparisons() {
    let (dir, input) = setup(true);
    let home = dir.path();
    let registration = edit_policy(home, |s| s + "\nmax_runs: 1\n").unwrap();
    let args = [input];
    let l = evaluate(home, "example", &args, &Stub).unwrap().1;
    let r = evaluate(home, "example", &args, &Stub).unwrap().1;
    assert_ne!(l["run_id"], r["run_id"]);
    assert_eq!(r["policy_version"], registration["policy_version"]);
    let result = compare::compare(
        home,
        "example",
        l["run_id"].as_str().unwrap(),
        r["run_id"].as_str().unwrap(),
        &Stub,
    )
    .unwrap()
    .1;
    assert_eq!(result["verdict"], "tie");
    assert!(result.get("observation").is_none());
    for run in [&l, &r, &result] {
        assert_eq!(
            evidence::verify(home, run["run_id"].as_str().unwrap(), None)
                .unwrap()
                .0,
            0
        );
    }
}

#[test]
fn policy_capabilities_are_opt_in_and_pinned() {
    let (dir, _) = setup(false);
    let home = dir.path();
    let change = |s: String| {
        s.replace("  reasoning: low","  reasoning: low\n  capabilities: {mcp_servers: [docs], skills: [layout], web_search: true}")
    };
    assert!(matches!(edit_policy(home, change), Err(Error::Unsupported)));
    let caps = home.join("capabilities");
    fs::create_dir_all(caps.join("mcp")).unwrap();
    fs::create_dir_all(caps.join("skills/layout")).unwrap();
    fs::write(caps.join("mcp/docs.url"), "https://docs.example.org/mcp").unwrap();
    fs::write(caps.join("skills/layout/SKILL.md"), "Consider alignment").unwrap();
    let record = edit_policy(home, |s| s).unwrap();
    assert!(registry::load(home, "example", &Stub).is_ok());
    fs::write(
        home.join("versions")
            .join(record["policy_version"].as_str().unwrap())
            .join("skill.layout.asset"),
        "changed",
    )
    .unwrap();
    assert!(matches!(
        registry::load(home, "example", &Stub),
        Err(Error::Integrity)
    ));
    assert!(codex::endpoint("https://user@other.host/path").is_err());
}

#[test]
#[cfg(unix)]
#[ignore = "runs the pinned Codex sandbox, no model"]
fn trusted_capture() {
    let (dir, input) = setup(false);
    let home = dir.path();
    fs::copy(home.join("candidate.png"), home.join("project/screen.png")).unwrap();
    let script = home.join("policies/example/collect");
    fs::write(
        &script,
        "#!/bin/sh\ncat \"$JUDGE_PROJECT/screen.png\" > \"$JUDGE_OUTPUT\"\n",
    )
    .unwrap();
    let replace = |s: String| {
        s.replace(
            "{type: direct}",
            r#"{type: capture, command: ["./collect"], timeout_seconds: 2}"#,
        )
    };
    edit_policy(home, replace).unwrap();
    assert!(matches!(
        evaluate(home, "example", &[input], &Stub),
        Err(Error::Args)
    ));
    let good = evaluate(home, "example", &[], &Stub).unwrap();
    assert_eq!(good.0, 0, "{good:?}");
    assert_eq!(good.1["checks"], "pass");
    for (script_text, code) in [
        ("exit 0", "capture_failed"),
        ("sleep 5", "capture_timeout"),
        (
            "ln -s \"$JUDGE_PROJECT/screen.png\" \"$JUDGE_OUTPUT\"",
            "capture_failed",
        ),
    ] {
        fs::write(&script, format!("#!/bin/sh\n{script_text}\n")).unwrap();
        edit_policy(home, |s| s).unwrap();
        let (exit, out) = evaluate(home, "example", &[], &Stub).unwrap();
        assert_eq!(exit, 4);
        assert_eq!(out["error"]["code"], code);
    }
}

#[test]
fn bundled_authoring_example_registers_without_private_data() {
    let (dir, _) = setup(false);
    let home = dir.path();
    let value = edit_policy(home, |_| {
        include_str!("../skills/judge-policy/references/example.yaml").replace(
            "/var/lib/judge/evidence/example",
            &serde_json::to_string(&home.join("sample-evidence")).unwrap(),
        )
    })
    .unwrap();
    assert_eq!(value["direct_inputs"], json!(["candidate"]));
    assert!(!value.to_string().contains("reference.png"));
}

#[test]
fn states_example_binds_two_submissions_and_hides_observations() {
    struct States;
    impl ModelBackend for States {
        fn judge(&self, request: Request) -> Result<Value, Error> {
            assert_eq!(request.images.len(), 3);
            assert_eq!(request.images[0], request.images[1]);
            assert_ne!(request.images[1], request.images[2]);
            Ok(json!(Response {
                criteria: vec![
                    decision("idle_matches", Verdict::Pass),
                    decision("alert_changes", Verdict::Pass),
                ],
            }))
        }
    }
    let (dir, _) = setup(false);
    let home = dir.path();
    let registration = edit_policy(home, |_| {
        include_str!("../examples/states.yaml").replace(
            "EVIDENCE_PATH",
            &serde_json::to_string(&home.join("runs")).unwrap(),
        )
    })
    .unwrap();
    assert_eq!(registration["direct_inputs"], json!(["idle", "alert"]));
    let args = [
        format!("alert={}", home.join("candidate.png").display()),
        format!(
            "idle={}",
            home.join("policies/example/reference.png").display()
        ),
    ];
    assert!(matches!(
        evaluate(home, "states", &args[..1], &States),
        Err(Error::Args)
    ));
    let (exit, result) = evaluate(home, "states", &args, &States).unwrap();
    assert_eq!(exit, 0);
    assert_eq!(result["verdict"], "pass");
    assert!(result.get("criteria").is_none());
    assert_eq!(
        evidence::verify(home, result["run_id"].as_str().unwrap(), None)
            .unwrap()
            .0,
        0
    );
}

#[test]
fn settings_walkthrough_registers_and_accepts_the_documented_input() {
    let (dir, _) = setup(false);
    let home = dir.path();
    let bundle = home.join("judge-policies/settings");
    let project = home.join("my-app");
    fs::create_dir_all(&bundle).unwrap();
    fs::create_dir_all(project.join("build")).unwrap();
    let yaml = include_str!("../doc/POLICIES.md")
        .split_once("```yaml\n")
        .unwrap()
        .1
        .split_once("\n```")
        .unwrap()
        .0
        .replace(
            "/home/alex/JudgeEvidence/settings",
            &serde_json::to_string(&home.join("settings-runs")).unwrap(),
        );
    let file = bundle.join("policy.yaml");
    fs::write(&file, yaml).unwrap();
    RgbImage::new(1280, 720)
        .save(bundle.join("approved.png"))
        .unwrap();
    let registration = registry::register(home, &file, &project, false, &Stub).unwrap();
    assert_eq!(registration["direct_inputs"], json!(["screenshot"]));
    let path = project.join("build/settings.png");
    RgbImage::new(1, 1).save(&path).unwrap();
    let (exit, result) = evaluate(
        home,
        "settings",
        &[format!("screenshot={}", path.display())],
        &Stub,
    )
    .unwrap();
    assert_eq!(exit, 0);
    assert_eq!(result["violations"][0]["check"], "dimensions");
}

#[test]
fn provider_policy_constraints_are_enforced_before_registration() {
    let template = include_str!("../examples/policy.yaml")
        .replace(
            "EVIDENCE_PATH",
            &serde_json::to_string(&env::temp_dir()).unwrap(),
        )
        .replace("  reasoning: low\n", "");
    let valid =
        |yaml: &str| serde_yaml::from_str::<Policy>(yaml).is_ok_and(|p| p.validate().is_ok());
    for name in [
        "claude-code",
        "gemini-cli",
        "openai-api",
        "anthropic-api",
        "google-api",
    ] {
        let yaml = template.replace("codex-cli", name);
        assert!(valid(&yaml));
        for bad in [
            "  capabilities: {web_search: true}",
            "  capabilities: {mcp_servers: [untrusted]}",
            "  api_key: should-never-be-stored",
            "  endpoint: https://example.com",
            "  reasoning: bogus",
        ] {
            assert!(!valid(
                &yaml.replace("model:\n", &format!("model:\n{bad}\n"))
            ));
        }
        for bad in ["../other", "a?key=x", "--other", "https://example.com"] {
            assert!(!valid(&yaml.replace("gpt-6.2-sol", bad)));
        }
        assert!(valid(&yaml.replace(
            "model:\n",
            "model:\n  capabilities: {skills: [layout]}\n"
        )));
    }
}

#[test]
fn changing_an_installed_cli_invalidates_the_policy_snapshot() {
    let (temp, _) = setup(false);
    let home = temp.path();
    fs::create_dir(home.join("bin")).unwrap();
    let command = home
        .join("bin")
        .join(format!("claude{}", env::consts::EXE_SUFFIX));
    fs::write(&command, "fixture version one").unwrap();
    edit_policy(home, |s| s.replace("codex-cli", "claude-code")).unwrap();
    registry::load(home, "example", &Stub).unwrap();
    fs::write(&command, "fixture version two").unwrap();
    assert!(matches!(
        registry::load(home, "example", &Stub),
        Err(Error::Integrity)
    ));
}

#[path = "document_tests.rs"]
mod documents;

#[test]
fn criterion_disclosures_are_explicit_and_unambiguous() {
    let parse = |fields: &str| {
        serde_yaml::from_str::<policy::Criterion>(&format!("id: rule\ninputs: [file]\n{fields}"))
    };
    for bad in [
        "",
        "public: false",
        "private: true",
        "public: null",
        "private: ''",
        "public: '  '\nprivate: grade",
        "public: tip\nprivate: ''",
        "requirement: old\nprivate: new",
        "public: tip\npublic: second",
        "public: tip\nprivat: typo",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    for fields in [
        "private: actual",
        "requirement: actual",
        "public: actual",
        "public: hint\nprivate: actual",
        "public: hint\nrequirement: actual",
    ] {
        let rule = parse(fields).unwrap();
        assert_eq!(
            json!(rule),
            json!({"id":"rule","inputs":["file"],"requirement":"actual"})
        );
    }
}

#[test]
fn public_reference_is_normalized_and_capture_code_is_never_disclosed() {
    let (dir, _) = setup(false);
    let home = dir.path();
    let bundle = home.join("policies/example");
    fs::write(bundle.join("secret-script"), "must never run").unwrap();
    edit_policy(home, |yaml| {
        yaml.replace("    source:", "    public: true\n    source:")
            .replace(
                "{type: direct}",
                "{type: capture, command: [secret-script, secret-arg], timeout_seconds: 2}",
            )
    })
    .unwrap();
    let installed = registry::load(home, "example", &Stub).unwrap();
    let view = describe::public_view(&installed, Some("reference")).unwrap();
    assert_eq!(view["direct_inputs"], json!([]));
    assert_eq!(view["inputs"][1]["source"], "capture");
    assert!(!view.to_string().contains("secret"));
    assert!(!view.to_string().contains("reference.png"));
    assert_eq!(view["reference"]["format"], "png");
    let path = Path::new(view["reference"]["path"].as_str().unwrap());
    assert!(!path.starts_with(home));
    let bytes = fs::read(path).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(path.parent().unwrap()).unwrap();
    assert_eq!(
        bytes,
        inputs::snapshot(
            &bundle.join("reference.png"),
            &installed.policy.inputs[0].checks
        )
        .unwrap()
        .bytes
    );
    assert!(matches!(
        describe::public_view(&installed, Some("candidate")),
        Err(Error::Args)
    ));
    assert!(!home.join("ledger.json").exists());
}
