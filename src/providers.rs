//! Route exclusively by the registered policy. Never retry through a different account.
use crate::{Error, ModelBackend, Policy, Request, Source, api, codex, policy::Backend};
use serde_json::Value;

pub struct Providers;

impl ModelBackend for Providers {
    fn validate(&self, policy: &Policy) -> Result<(), Error> {
        let kind = policy.model.backend;
        let capture = policy
            .inputs
            .iter()
            .any(|i| matches!(i.source, Source::Capture { .. }));
        if kind.is_cli() || capture {
            codex::Codex.validate(policy)?;
        }
        Ok(())
    }

    fn judge(&self, mut request: Request<'_>) -> Result<Value, Error> {
        let kind = request.policy.model.backend;
        if kind == Backend::CodexCli {
            return codex::Codex.judge(request);
        }
        let mut prompt = String::new();
        for name in &request.policy.model.capabilities.skills {
            let bytes = request
                .assets
                .get(&format!("skill.{name}"))
                .ok_or(Error::Integrity)?;
            let text = std::str::from_utf8(bytes).map_err(|_| Error::Integrity)?;
            prompt.push_str(&format!("Owner-approved skill {name}:\n{text}\n"));
        }
        prompt.push_str("Use no tools. ");
        prompt.push_str(&request.prompt);
        request.prompt = prompt;
        match kind {
            Backend::ClaudeCode | Backend::GeminiCli => {
                request.launcher.ok_or(Error::Integrity)?.judge(request)
            }
            _ => api::judge(request),
        }
    }
}

pub fn adapter_hash(kind: Backend) -> String {
    use crate::hash;
    let mut parts = vec![hash(include_bytes!("providers.rs"))];
    if kind.is_cli() {
        parts.push(hash(include_bytes!("codex.rs")));
    }
    if kind != Backend::CodexCli {
        parts.push(hash(include_bytes!("api.rs")));
        if kind.is_cli() {
            parts.push(hash(include_bytes!("cli.rs")));
        }
    }
    hash(parts.join(":").as_bytes())
}
