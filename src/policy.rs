use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema_version: u32,
    pub id: String,
    pub inputs: [Input; 2],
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
    Policy { path: PathBuf },
    Direct {},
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
    mcp_servers: Vec<String>,
    skills: Vec<String>,
    web_search: bool,
}

pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

impl Policy {
    // The prototype supports one reference and one direct candidate, in either order.
    pub fn pair(&self) -> Option<(&Input, &Input)> {
        let reference = self
            .inputs
            .iter()
            .find(|i| matches!(i.source, Source::Policy { .. }))?;
        let direct = self
            .inputs
            .iter()
            .find(|i| matches!(i.source, Source::Direct {}))?;
        let mut ids = HashSet::new();
        let caps = &self.model.capabilities;
        let valid = self.schema_version == 1
            && self.max_runs > 0
            && self.evidence.directory.is_absolute()
            && self.model.backend == "codex-cli"
            && !self.model.name.trim().is_empty()
            && !self.model.reasoning.trim().is_empty()
            && self.model.timeout_seconds > 0
            && !caps.web_search
            && caps.skills.is_empty()
            && caps.mcp_servers.is_empty()
            && (!self.confidential || self.feedback == Feedback::VerdictOnly)
            && reference.id != direct.id
            && self.inputs.iter().all(|i| {
                let c = &i.checks;
                valid_id(&i.id)
                    && c.width > 0
                    && c.height > 0
                    && c.max_bytes > 0
                    && !c.formats.is_empty()
                    && c.formats
                        .iter()
                        .all(|f| matches!(f.as_str(), "png" | "jpeg"))
            })
            && !self.criteria.is_empty()
            && self.criteria.iter().all(|c| {
                valid_id(&c.id)
                    && ids.insert(&c.id)
                    && !c.requirement.trim().is_empty()
                    && c.inputs.len() == 2
                    && c.inputs.contains(&reference.id)
                    && c.inputs.contains(&direct.id)
            });
        valid.then_some((reference, direct))
    }
}
