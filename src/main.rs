mod codex;
mod inputs;
mod policy;

use clap::Parser;
use policy::{Feedback, Policy, Source};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(version, about)]
enum Cli {
    /// Evaluate a single direct candidate against a registered reference.
    Evaluate {
        #[arg(long)]
        policy: String,
        #[arg(long, value_name = "NAME=PATH")]
        input: String,
    },
}

#[derive(Debug)]
enum Error {
    Args,
    Policy,
    Budget,
    Auth,
    Unsupported,
    Input,
    Backend,
    Timeout,
    InvalidResponse,
    Storage,
}

impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::Storage
    }
}

impl Error {
    fn response(&self) -> (u8, Value) {
        let (exit, code, message) = match self {
            Self::Args => (
                2,
                "invalid_request",
                "Expected judge evaluate --policy ID --input NAME=PATH.",
            ),
            Self::Policy => (
                3,
                "invalid_policy",
                "The policy or reference is missing, invalid or unsupported.",
            ),
            Self::Budget => (
                3,
                "budget_exhausted",
                "No runs remain for this policy version.",
            ),
            Self::Auth => (
                4,
                "subscription_required",
                "A file-backed Codex ChatGPT login is required.",
            ),
            Self::Unsupported => (
                4,
                "backend_unsupported",
                "The pinned Codex CLI or sandbox is unavailable.",
            ),
            Self::Input => (
                4,
                "input_unavailable",
                "The candidate must be a readable regular file.",
            ),
            Self::Backend => (4, "backend_failed", "Sandboxed Codex evaluation failed."),
            Self::Timeout => (4, "backend_timeout", "Codex exceeded the policy timeout."),
            Self::InvalidResponse => (
                4,
                "invalid_response",
                "Codex returned an invalid judgement.",
            ),
            Self::Storage => (
                4,
                "storage_failed",
                "Judge could not stage or save the run.",
            ),
        };
        (
            exit,
            json!({"schema_version":1,"error":{"code":code,"message":message}}),
        )
    }
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Response {
    criteria: Vec<Decision>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    id: String,
    verdict: Verdict,
    observation: String,
}

#[derive(Deserialize, Serialize, PartialEq, Clone, Copy, Debug)]
#[serde(rename_all = "lowercase")]
enum Verdict {
    Pass,
    Fail,
    Inconclusive,
}

impl Response {
    fn verdict(&self, policy: &Policy) -> Result<Verdict, Error> {
        if self.criteria.len() != policy.criteria.len() {
            return Err(Error::InvalidResponse);
        }
        let mut overall = Verdict::Pass;
        for criterion in &policy.criteria {
            let d = self
                .criteria
                .iter()
                .find(|d| d.id == criterion.id)
                .ok_or(Error::InvalidResponse)?;
            if d.verdict != Verdict::Pass && d.observation.trim().is_empty() {
                return Err(Error::InvalidResponse);
            }
            if d.verdict == Verdict::Fail || overall == Verdict::Pass {
                overall = d.verdict;
            }
        }
        Ok(overall)
    }
}

trait ModelBackend {
    fn judge(&self, policy: &Policy, images: [&[u8]; 2]) -> Result<Response, Error>;
}

// Exclusive directory creation reserves a slot even across concurrent CLI processes.
// This prototype leaves interrupted reservations in place and never retries a call.
fn reserve(dir: &Path, max_runs: u32) -> Result<PathBuf, Error> {
    fs::create_dir_all(dir)?;
    for slot in 1..=max_runs {
        let path = dir.join(format!("run_{slot:04}"));
        let mut builder = fs::DirBuilder::new();
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::Budget)
}

fn evaluate(
    dir: &Path,
    id: &str,
    input: &str,
    backend: &impl ModelBackend,
) -> Result<(u8, Value), Error> {
    if !policy::valid_id(id) {
        return Err(Error::Args);
    }
    let base = dir
        .join("policies")
        .join(id)
        .canonicalize()
        .map_err(|_| Error::Policy)?;
    let raw = fs::read(base.join("policy.yaml")).map_err(|_| Error::Policy)?;
    let policy: Policy = serde_yaml::from_slice(&raw).map_err(|_| Error::Policy)?;
    if policy.id != id {
        return Err(Error::Policy);
    }
    let (reference, direct) = policy.pair().ok_or(Error::Policy)?;
    let (name, path) = input.split_once('=').ok_or(Error::Args)?;
    if name != direct.id || path.is_empty() {
        return Err(Error::Args);
    }
    let Source::Policy { path: relative } = &reference.source else {
        return Err(Error::Policy);
    };
    let target = base
        .join(relative)
        .canonicalize()
        .map_err(|_| Error::Policy)?;
    if relative.is_absolute() || !target.starts_with(&base) {
        return Err(Error::Policy);
    }
    let target = inputs::snapshot(&target, &reference.checks).map_err(|_| Error::Policy)?;
    let digest = hash(&raw);
    let version = hash(format!("{digest}{}", target.original_hash).as_bytes());
    let run = reserve(&policy.evidence.directory.join(&version), policy.max_runs)?;
    let mut record = json!({"schema_version":1,"policy":id,"policy_version":version,
        "run_id":run.file_name().unwrap().to_string_lossy(),"operation":"evaluate"});
    let mut evidence = json!({"policy_sha256":digest,"model":policy.model,
        "reference":{"id":reference.id,"sha256":target.original_hash,"normalized_sha256":hash(&target.png)},
        "model_called":false});
    let result = (|| -> Result<(), Error> {
        fs::write(run.join("policy.yaml"), &raw)?;
        fs::write(run.join("reference.png"), &target.png)?;
        let candidate = match inputs::snapshot(Path::new(path), &direct.checks) {
            Ok(c) => c,
            Err("unavailable") => return Err(Error::Input),
            Err(check) => {
                record["checks"] = json!("fail");
                record["verdict"] = json!("fail");
                record["violations"] = json!([{"input":direct.id,"check":check}]);
                return Ok(());
            }
        };
        fs::write(run.join("candidate.png"), &candidate.png)?;
        evidence["candidate"] = json!({"id":direct.id,"sha256":candidate.original_hash,"normalized_sha256":hash(&candidate.png)});
        record["checks"] = json!("pass");
        evidence["model_called"] = json!(true);
        evidence["codex_version"] = json!(codex::VERSION);
        let response = backend.judge(&policy, [&target.png, &candidate.png])?;
        record["verdict"] = json!(response.verdict(&policy)?);
        record["criteria"] = json!(response.criteria);
        Ok(())
    })();
    let (exit, mut public) = match result {
        Ok(()) => (0, record.clone()),
        Err(error) => {
            let (exit, mut envelope) = error.response();
            record["error"] = envelope["error"].clone();
            envelope["run_id"] = record["run_id"].clone();
            (exit, envelope)
        }
    };
    evidence["result"] = record;
    let mut staged = tempfile::NamedTempFile::new_in(&run)?;
    staged.write_all(evidence.to_string().as_bytes())?;
    staged.as_file().sync_all()?;
    staged
        .persist_noclobber(run.join("record.json"))
        .map_err(|_| Error::Storage)?;
    if policy.feedback == Feedback::VerdictOnly {
        public.as_object_mut().unwrap().retain(|key, _| {
            matches!(
                key.as_str(),
                "schema_version"
                    | "policy"
                    | "policy_version"
                    | "operation"
                    | "run_id"
                    | "verdict"
                    | "error"
            )
        });
    }
    Ok((exit, public))
}

fn main() -> ExitCode {
    let result = match Cli::try_parse() {
        Ok(Cli::Evaluate { policy, input }) => {
            let home = env::var_os("JUDGE_HOME")
                .map(PathBuf::from)
                .or_else(|| env::home_dir().map(|p| p.join(".judge")));
            home.ok_or(Error::Policy)
                .and_then(|dir| evaluate(&dir, &policy, &input, &codex::Codex))
        }
        Err(e) if !e.use_stderr() => {
            let _ = e.print();
            return ExitCode::SUCCESS;
        }
        Err(_) => Err(Error::Args),
    };
    let (status, response) = result.unwrap_or_else(|e| e.response());
    println!("{response}");
    ExitCode::from(status)
}

#[cfg(test)]
mod tests;
