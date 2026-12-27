mod codex;
mod engine;
mod inputs;
mod policy;
mod registry;
use engine::evaluate;

use clap::Parser;
use policy::{Feedback, Policy, Source};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(version, about)]
enum Cli {
    /// Register a policy and its project assignment.
    #[command(subcommand)]
    Policy(PolicyCmd),
    /// Evaluate all named files against the assigned policy.
    Evaluate {
        #[arg(long)]
        policy: String,
        #[arg(long, value_name = "NAME=PATH")]
        input: Vec<String>,
    },
}

#[derive(clap::Subcommand)]
enum PolicyCmd {
    Register {
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        replace: bool,
    },
}

#[derive(Debug)]
enum Error {
    Args,
    Policy,
    Budget,
    Conflict,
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
                "Invalid command or input selection. See judge --help.",
            ),
            Self::Policy => (
                3,
                "invalid_policy",
                "The policy or reference is missing, invalid or unsupported.",
            ),
            Self::Conflict => (
                3,
                "assignment_conflict",
                "A different assignment exists. Owners may register with --replace.",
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

struct Request<'a> {
    policy: &'a Policy,
    images: Vec<&'a [u8]>,
    schema: Value,
    prompt: String,
}
trait ModelBackend {
    fn validate(&self, _: &Policy) -> Result<(), Error> {
        Ok(())
    }
    fn judge(&self, request: Request<'_>) -> Result<Value, Error>;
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

fn main() -> ExitCode {
    let result = match Cli::try_parse() {
        Ok(command) => {
            let home = env::var_os("JUDGE_HOME")
                .map(PathBuf::from)
                .or_else(|| env::home_dir().map(|p| p.join(".judge")));
            home.ok_or(Error::Policy).and_then(|dir| match command {
                Cli::Evaluate { policy, input } => evaluate(&dir, &policy, &input, &codex::Codex),
                Cli::Policy(PolicyCmd::Register {
                    file,
                    project,
                    replace,
                }) => registry::register(&dir, &file, &project, replace, &codex::Codex)
                    .map(|v| (0, v)),
            })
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
