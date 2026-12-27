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
    // Keep registered v1 snapshots readable without rewriting their hashed YAML.
    #[serde(rename = "max_runs")]
    _legacy_max_runs: Option<std::num::NonZeroU32>,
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
    pub public: Option<bool>,
}

impl Input {
    pub fn is_public(&self) -> bool {
        self.public
            .unwrap_or(matches!(self.source, Source::Direct {}))
    }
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

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Checks {
    Image {
        formats: Vec<ImageFormat>,
        max_bytes: u64,
        width: u32,
        height: u32,
        alpha: Alpha,
    },
    Document {
        formats: [DocumentFormat; 1],
        max_bytes: u64,
    },
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Png,
    Jpeg,
}

#[derive(Deserialize, Serialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum DocumentFormat {
    Text,
    Json,
}

impl Checks {
    pub fn max_bytes(&self) -> u64 {
        match self {
            Self::Image { max_bytes, .. } | Self::Document { max_bytes, .. } => *max_bytes,
        }
    }

    fn valid(&self) -> bool {
        self.max_bytes() > 0
            && match self {
                Self::Image {
                    formats,
                    width,
                    height,
                    ..
                } => !formats.is_empty() && *width > 0 && *height > 0,
                Self::Document { .. } => true,
            }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::Image { .. } => "png",
            Self::Document {
                formats: [DocumentFormat::Text],
                ..
            } => "txt",
            Self::Document {
                formats: [DocumentFormat::Json],
                ..
            } => "json",
        }
    }
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Alpha {
    Opaque,
    Any,
}

// Both evaluation and comparison serialize only the effective grading rule.
#[derive(Serialize, Deserialize)]
#[serde(try_from = "CriterionSpec")]
pub struct Criterion {
    pub id: String,
    pub inputs: Vec<String>,
    pub requirement: String,
    #[serde(skip_serializing)]
    pub public: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CriterionSpec {
    id: String,
    inputs: Vec<String>,
    #[serde(default, deserialize_with = "criterion_text")]
    public: Option<String>,
    #[serde(default, alias = "requirement", deserialize_with = "criterion_text")]
    private: Option<String>,
}

// Reject booleans such as `public: false` instead of publishing them as prose.
fn criterion_text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(text) if !text.trim().is_empty() => Ok(Some(text)),
        _ => Err(serde::de::Error::custom("expected nonempty criterion text")),
    }
}

impl TryFrom<CriterionSpec> for Criterion {
    type Error = &'static str;

    fn try_from(spec: CriterionSpec) -> Result<Self, Self::Error> {
        let requirement = spec
            .private
            .or_else(|| spec.public.clone())
            .ok_or("missing grading rule")?;
        Ok(Self {
            id: spec.id,
            inputs: spec.inputs,
            requirement,
            public: spec.public,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Backend {
    CodexCli,
    ClaudeCode,
    GeminiCli,
    OpenaiApi,
    AnthropicApi,
    GoogleApi,
}

impl Backend {
    pub fn is_cli(self) -> bool {
        matches!(self, Self::CodexCli | Self::ClaudeCode | Self::GeminiCli)
    }

    fn supports(self, effort: &str) -> bool {
        if effort == "default" {
            return true;
        }
        match self {
            Self::CodexCli | Self::OpenaiApi => {
                matches!(effort, "minimal" | "low" | "medium" | "high" | "xhigh")
            }
            Self::ClaudeCode | Self::AnthropicApi => {
                matches!(effort, "low" | "medium" | "high" | "xhigh" | "max")
            }
            Self::GoogleApi => matches!(effort, "minimal" | "low" | "medium" | "high"),
            Self::GeminiCli => false,
        }
    }
}

fn default_reasoning() -> String {
    "default".into()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub backend: Backend,
    pub name: String,
    #[serde(default = "default_reasoning")]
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
            || !self.evidence.directory.is_absolute()
            || self.model.name.is_empty()
            || self.model.name.len() > 200
            || !self.model.name.as_bytes()[0].is_ascii_alphanumeric()
            || !self
                .model
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
            || self.model.timeout_seconds == 0
            || !self.model.backend.supports(&self.model.reasoning)
            || (self.model.backend != Backend::CodexCli
                && (caps.web_search || !caps.mcp_servers.is_empty()))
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
        // Each candidate appears twice when comparing two evaluations.
        let file_count: usize = self
            .inputs
            .iter()
            .map(|i| {
                if matches!(i.source, Source::Policy { .. }) {
                    1
                } else {
                    2
                }
            })
            .sum();
        if file_count > 20 {
            return Err(Error::Unsupported);
        }
        let mut ids = HashSet::new();
        for input in &self.inputs {
            if let Source::Capture {
                command,
                timeout_seconds,
            } = &input.source
                && (*timeout_seconds == 0
                    || command.first().is_none_or(|s| s.is_empty())
                    || command.iter().any(|arg| arg.contains('\0')))
            {
                return Err(Error::Policy);
            }
            if !valid_id(&input.id)
                || !ids.insert(&input.id)
                || !input.checks.valid()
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
