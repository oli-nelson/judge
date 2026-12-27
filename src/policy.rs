use crate::Error;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema_version: u32,
    pub id: String,
    pub inputs: Vec<Input>,
    pub criteria: Vec<Criterion>,
    pub model: Model,
    pub evidence: Evidence,
    pub confidential: bool,
    pub feedback: Feedback,
    pub max_runs: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub directory: PathBuf,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Feedback {
    Observations,
    VerdictOnly,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub id: String,
    pub source: Source,
    pub checks: Checks,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Source {
    Policy {
        path: PathBuf,
    },
    Direct {},
    Capture {
        command: Vec<String>,
        timeout_seconds: u64,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checks {
    pub formats: Vec<String>,
    pub max_bytes: u64,
    pub width: u32,
    pub height: u32,
    pub alpha: Alpha,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Alpha {
    Opaque,
    Any,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Criterion {
    pub id: String,
    pub inputs: Vec<String>,
    pub requirement: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub backend: String,
    pub name: String,
    pub reasoning: String,
    pub timeout_seconds: u64,
    #[serde(default)]
    pub capabilities: Capabilities,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Capabilities {
    pub mcp_servers: Vec<String>,
    pub skills: Vec<String>,
    pub web_search: bool,
}

pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

impl Policy {
    pub fn validate(&self) -> Result<(), Error> {
        let caps = &self.model.capabilities;
        if self.schema_version != 1
            || !valid_id(&self.id)
            || self.max_runs == 0
            || !self.evidence.directory.is_absolute()
            || self.model.backend != "codex-cli"
            || self.model.name.trim().is_empty()
            || self.model.timeout_seconds == 0
            || !matches!(
                self.model.reasoning.as_str(),
                "minimal" | "low" | "medium" | "high" | "xhigh"
            )
            || !caps
                .skills
                .iter()
                .chain(&caps.mcp_servers)
                .all(|name| valid_id(name))
            || (self.confidential
                && (caps.web_search
                    || !caps.skills.is_empty()
                    || !caps.mcp_servers.is_empty()
                    || self.feedback != Feedback::VerdictOnly))
            || self.criteria.is_empty()
            || self.inputs.is_empty()
        {
            return Err(Error::Policy);
        }
        let mut ids = HashSet::new();
        for input in &self.inputs {
            if let Source::Capture {
                command,
                timeout_seconds,
            } = &input.source
            {
                if *timeout_seconds == 0
                    || command.first().is_none_or(|s| s.is_empty())
                    || command.iter().any(|arg| arg.contains('\0'))
                {
                    return Err(Error::Policy);
                }
            }
            let c = &input.checks;
            if !valid_id(&input.id)
                || !ids.insert(&input.id)
                || c.width == 0
                || c.height == 0
                || c.max_bytes == 0
                || c.formats.is_empty()
                || !c
                    .formats
                    .iter()
                    .all(|f| matches!(f.as_str(), "png" | "jpeg"))
                || !self.criteria.iter().any(|r| r.inputs.contains(&input.id))
            {
                return Err(Error::Policy);
            }
        }
        let mut criteria = HashSet::new();
        for rule in &self.criteria {
            let mut used = HashSet::new();
            if !valid_id(&rule.id)
                || !criteria.insert(&rule.id)
                || rule.requirement.trim().is_empty()
                || !rule
                    .inputs
                    .iter()
                    .all(|id| ids.contains(id) && used.insert(id))
                || !self.inputs.iter().any(|i| {
                    rule.inputs.contains(&i.id) && !matches!(i.source, Source::Policy { .. })
                })
            {
                return Err(Error::Policy);
            }
        }
        Ok(())
    }

    pub fn bind(&self, args: &[String]) -> Result<BTreeMap<String, PathBuf>, Error> {
        let mut bound = BTreeMap::new();
        for arg in args {
            let (id, path) = arg.split_once('=').ok_or(Error::Args)?;
            if path.is_empty() || bound.insert(id.to_owned(), PathBuf::from(path)).is_some() {
                return Err(Error::Args);
            }
        }
        for i in &self.inputs {
            if matches!(i.source, Source::Direct {}) != bound.contains_key(&i.id) {
                return Err(Error::Args);
            }
        }
        if bound.len()
            != self
                .inputs
                .iter()
                .filter(|i| matches!(i.source, Source::Direct {}))
                .count()
        {
            return Err(Error::Args);
        }
        Ok(bound)
    }
}
