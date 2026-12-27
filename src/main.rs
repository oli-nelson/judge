mod api;
mod capture;
mod cli;
mod codex;
mod compare;
mod describe;
mod engine;
mod evidence;
mod inputs;
mod policy;
mod pretty;
mod providers;
mod registry;
mod skills;
#[cfg(windows)]
mod windows;
use engine::evaluate;

use clap::Parser;
use policy::{Feedback, Policy, Source};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env, io,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// Show a terminal report instead of JSON. Set NO_COLOR=1 to disable color.
    #[arg(long, global = true)]
    pretty: bool,
    #[command(subcommand)]
    command: Cli,
}

#[derive(clap::Subcommand)]
enum Cli {
    /// Print plain-text guidance for agents on submission integrity.
    Integrity,
    /// Manage bundled skills for the calling agent.
    #[command(subcommand)]
    Skills(skills::Command),
    /// Compare two completed evaluations of the same policy.
    Compare {
        #[arg(long)]
        policy: String,
        #[arg(long)]
        left: String,
        #[arg(long)]
        right: String,
    },
    /// Check saved evidence against the local registry.
    #[command(subcommand)]
    Evidence(EvidenceCmd),
    /// Register a policy or inspect its public submission requirements.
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
enum EvidenceCmd {
    Verify {
        #[arg(long)]
        run: String,
        #[arg(long)]
        policy_file: Option<PathBuf>,
    },
}

#[derive(clap::Subcommand)]
enum PolicyCmd {
    /// Show public inputs and criteria without calling a model.
    Describe {
        #[arg(long)]
        policy: String,
        /// Include a published document or save a temporary PNG and show its path.
        #[arg(long, value_name = "ID")]
        reference: Option<String>,
    },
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
    Conflict,
    SkillConflict,
    Auth,
    ProviderAuth,
    RateLimit,
    Unsupported,
    Input,
    Backend,
    Timeout,
    InvalidResponse,
    Storage,
    Integrity,
    Corrupt,
    Capture,
    CaptureTimeout,
    Evidence,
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
            Self::SkillConflict => (
                2,
                "skill_conflict",
                "Conflicting skill file or unsafe destination. Check the path before using --force.",
            ),
            Self::Conflict => (
                3,
                "assignment_conflict",
                "A different assignment exists. Owners may register with --replace.",
            ),
            Self::Auth => (
                4,
                "subscription_required",
                "A file-backed Codex ChatGPT login is required.",
            ),
            Self::ProviderAuth => (
                4,
                "provider_auth_failed",
                "The selected provider credentials are missing or rejected.",
            ),
            Self::RateLimit => (
                4,
                "provider_rate_limited",
                "The selected provider rate or quota limit was reached.",
            ),
            Self::Unsupported => (
                4,
                "backend_unsupported",
                "The selected backend, configuration or sandbox is unavailable.",
            ),
            Self::Input => (
                4,
                "input_unavailable",
                "The candidate must be a readable regular file.",
            ),
            Self::Backend => (4, "backend_failed", "The selected model backend failed."),
            Self::Timeout => (
                4,
                "backend_timeout",
                "The model backend exceeded the policy timeout.",
            ),
            Self::InvalidResponse => (
                4,
                "invalid_response",
                "The model backend returned an invalid judgement.",
            ),
            Self::Capture => (
                4,
                "capture_failed",
                "The capture did not produce a usable output file.",
            ),
            Self::CaptureTimeout => (4, "capture_timeout", "The capture command timed out."),
            Self::Corrupt => (
                4,
                "evidence_integrity_failed",
                "Saved evidence is missing or changed.",
            ),
            Self::Integrity => (
                4,
                "policy_integrity_failed",
                "Installed policy or assets failed integrity checks.",
            ),
            Self::Evidence => (
                4,
                "evidence_write_failed",
                "Could not commit judgement evidence.",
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
    launcher: Option<&'a cli::Launcher>,
    policy: &'a Policy,
    assets: &'a std::collections::BTreeMap<String, Vec<u8>>,
    images: Vec<&'a [u8]>,
    schema: Value,
    instructions: String,
    user_input: String,
}
trait ModelBackend {
    fn validate(&self, _: &Policy) -> Result<(), Error> {
        Ok(())
    }
    fn judge(&self, request: Request<'_>) -> Result<Value, Error>;
}

fn print_result((status, response): (u8, Value), pretty: bool) -> ExitCode {
    if pretty {
        pretty::print(&response);
    } else {
        println!("{response}");
    }
    ExitCode::from(status)
}

fn dispatch(command: Cli, pretty: bool) -> Result<ExitCode, Error> {
    let state = || {
        env::var_os("JUDGE_HOME")
            .map(PathBuf::from)
            .or_else(|| env::home_dir().map(|p| p.join(".judge")))
            .ok_or(Error::Policy)
    };
    let result = match command {
        Cli::Integrity => {
            print!("{}", include_str!("integrity.txt"));
            return Ok(ExitCode::SUCCESS);
        }
        Cli::Skills(cmd) => skills::run(cmd),
        Cli::Evidence(EvidenceCmd::Verify { run, policy_file }) => {
            evidence::verify(&state()?, &run, policy_file.as_deref())
        }
        Cli::Compare {
            policy,
            left,
            right,
        } => {
            let home = state()?;
            compare::compare(&home, &policy, &left, &right, &providers::Providers)
        }
        Cli::Evaluate { policy, input } => {
            let home = state()?;
            evaluate(&home, &policy, &input, &providers::Providers)
        }
        Cli::Policy(PolicyCmd::Describe { policy, reference }) => {
            let installed = registry::load(&state()?, &policy, &providers::Providers)?;
            describe::public_view(&installed, reference.as_deref()).map(|value| (0, value))
        }
        Cli::Policy(PolicyCmd::Register {
            file,
            project,
            replace,
        }) => {
            let home = state()?;
            registry::register(&home, &file, &project, replace, &providers::Providers)
                .map(|v| (0, v))
        }
    }?;
    Ok(print_result(result, pretty))
}

fn main() -> ExitCode {
    let args = match Args::try_parse() {
        Ok(args) => args,
        Err(e) if !e.use_stderr() => {
            let _ = e.print();
            return ExitCode::SUCCESS;
        }
        Err(_) => {
            // Parsing failed, so recover only the display preference.
            let pretty = env::args_os()
                .skip(1)
                .take_while(|a| a != "--")
                .any(|a| a == "--pretty");
            return print_result(Error::Args.response(), pretty);
        }
    };
    dispatch(args.command, args.pretty)
        .unwrap_or_else(|error| print_result(error.response(), args.pretty))
}

#[cfg(test)]
mod tests;
