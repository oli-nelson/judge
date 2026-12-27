//! Build the public view from a verified assignment. Never serialize the
//! policy, source configuration or grading rules into this response.
use crate::{
    Error, Source, inputs,
    policy::{Checks, Input},
    registry::Installed,
};
use serde_json::{Value, json};

pub fn public_view(installed: &Installed, reference: Option<&str>) -> Result<Value, Error> {
    let policy = &installed.policy;
    let mut direct = Vec::new();
    let mut inputs = Vec::new();
    let mut visible = Vec::new();
    for input in &policy.inputs {
        let source = match input.source {
            Source::Direct {} => {
                direct.push(&input.id);
                "direct"
            }
            _ if !input.is_public() => continue,
            Source::Policy { .. } => "policy",
            Source::Capture { .. } => "capture",
        };
        let mut item = json!({"id":input.id,"source":source});
        if input.is_public() {
            item["checks"] = json!(input.checks);
        }
        inputs.push(item);
        visible.push(&input.id);
    }

    let mut criteria = Vec::new();
    for rule in &policy.criteria {
        if let Some(text) = &rule.public {
            let ids: Vec<_> = rule
                .inputs
                .iter()
                .filter(|id| visible.contains(id))
                .collect();
            criteria.push(json!({"id":rule.id,"inputs":ids,"requirement":text}));
        }
    }

    let mut result = json!({
        "schema_version":1,
        "policy":policy.id,
        "policy_version":installed.assignment.version,
        "direct_inputs":direct,
        "inputs":inputs,
        "criteria":criteria
    });
    if let Some(id) = reference {
        // Private and unknown IDs deliberately produce the same error.
        let input = policy
            .inputs
            .iter()
            .find(|i| i.id == id && i.is_public() && matches!(i.source, Source::Policy { .. }))
            .ok_or(Error::Args)?;
        result["reference"] = reference_content(installed, input)?;
    }
    Ok(result)
}

fn reference_content(installed: &Installed, input: &Input) -> Result<Value, Error> {
    let raw = installed.assets.get(&input.id).ok_or(Error::Integrity)?;
    let snapshot = inputs::normalize(raw, &input.checks).map_err(|_| Error::Integrity)?;
    Ok(match &input.checks {
        Checks::Image { .. } => {
            let mut builder = tempfile::Builder::new();
            builder.prefix("judge-reference-");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                builder.permissions(std::fs::Permissions::from_mode(0o700));
            }
            let dir = builder.tempdir()?;
            let path = std::path::absolute(dir.path().join("preview.png"))?;
            let display_path = path.to_str().ok_or(Error::Storage)?;
            crate::registry::publish(&path, &snapshot.bytes)?;
            // The caller opens the copy after this process exits.
            let _ = dir.keep();
            json!({
                "id":input.id, "format":"png", "path":display_path,
                "instruction":"Open this temporary PNG with an image viewer. Remove the copy when finished."
            })
        }
        Checks::Document {
            formats: [format], ..
        } => {
            let text = String::from_utf8(snapshot.bytes).map_err(|_| Error::Integrity)?;
            json!({"id":input.id,"format":format,"text":text})
        }
    })
}
