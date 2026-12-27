use crate::{
    Error, ModelBackend, Policy, Request, Source, engine,
    evidence::{self, Saved},
    registry,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Judgements {
    criteria: Vec<Decision>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    criterion: String,
    winner: String,
    observations: Observations,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observations {
    #[serde(rename = "A")]
    a: String,
    #[serde(rename = "B")]
    b: String,
}

fn request<'a>(installed: &'a registry::Installed, a: &'a Saved, b: &'a Saved) -> Request<'a> {
    let policy = &installed.policy;
    let mut labels = Vec::new();
    let mut images = Vec::new();
    for input in &policy.inputs {
        let id = &input.id;
        if matches!(input.source, Source::Policy { .. }) {
            labels.push(json!({"reference":id}));
            images.push(a.images[id].as_slice());
        } else {
            for (label, src) in [("A", a), ("B", b)] {
                labels.push(json!({"candidate":id,"side":label}));
                images.push(src.images[id].as_slice());
            }
        }
    }
    let ids: Vec<_> = policy.criteria.iter().map(|c| &c.id).collect();
    let schema = json!({
        "type":"object","additionalProperties":false,"required":["criteria"],
        "properties":{"criteria":{"type":"array","items":{
            "type":"object","additionalProperties":false,"required":["criterion","winner","observations"],
            "properties":{"criterion":{"type":"string","enum":ids},
                "winner":{"type":"string","enum":["A","B","tie","inconclusive"]},
                "observations":{"type":"object","additionalProperties":false,"required":["A","B"],
                    "properties":{"A":{"type":"string"},"B":{"type":"string"}}}}
        }}}
    });
    let data = json!({"images":labels,"criteria":policy.criteria});
    let prompt = format!(
        "{} Compare A and B on each requirement, using both variants of each listed candidate ID. Pick the closer side, tie for no meaningful difference, or inconclusive. Describe each side separately without side labels in the prose. {data}",
        engine::INSTRUCTIONS
    );
    Request {
        launcher: installed.launcher.as_ref(),
        policy,
        assets: &installed.assets,
        images,
        schema,
        prompt,
    }
}

fn decide(policy: &Policy, raw: Value, swap: bool, result: &mut Value) -> Result<(), Error> {
    let judgements: Judgements = serde_json::from_value(raw).map_err(|_| Error::InvalidResponse)?;
    if judgements.criteria.len() != policy.criteria.len() {
        return Err(Error::InvalidResponse);
    }
    let mut first = None;
    for rule in &policy.criteria {
        let d = judgements
            .criteria
            .iter()
            .find(|d| d.criterion == rule.id)
            .ok_or(Error::InvalidResponse)?;
        if !matches!(d.winner.as_str(), "A" | "B" | "tie" | "inconclusive")
            || d.observations.a.trim().is_empty()
            || d.observations.b.trim().is_empty()
        {
            return Err(Error::InvalidResponse);
        }
        if d.winner != "tie" && first.is_none() {
            first = Some(d)
        }
    }
    if let Some(d) = first {
        let obs = &d.observations;
        let (left, right) = if swap {
            (&obs.b, &obs.a)
        } else {
            (&obs.a, &obs.b)
        };
        result["criterion"] = json!(d.criterion);
        result["observations"] = json!({"left":left,"right":right});
        result["verdict"] = json!(match d.winner.as_str() {
            "inconclusive" => "inconclusive",
            winner if (winner == "B") == swap => "left",
            _ => "right",
        });
    } else {
        result["verdict"] = json!("tie");
        result["observation"] = json!("No meaningful difference across criteria.");
    }
    Ok(())
}

pub fn compare(
    home: &Path,
    id: &str,
    left: &str,
    right: &str,
    backend: &impl ModelBackend,
) -> Result<(u8, Value), Error> {
    let installed = registry::load(home, id, backend)?;
    let l = evidence::selection(&installed, left)?;
    let r = evidence::selection(&installed, right)?;
    engine::execute(&installed, "compare", |_, result, record| {
        result["left"] = json!(left);
        result["right"] = json!(right);
        record["sources"] = json!({(left):l.digest,(right):r.digest});
        if l.images == r.images {
            result["verdict"] = json!("tie");
            result["observation"] = json!("All corresponding normalized images are identical.");
            return Ok(());
        }
        let mut coin = [0];
        getrandom::fill(&mut coin).map_err(|_| Error::Storage)?;
        let swap = coin[0] & 1 == 1;
        let (a, b) = if swap { (&r, &l) } else { (&l, &r) };
        record["order"] =
            json!({"A":a.record["result"]["run_id"],"B":b.record["result"]["run_id"]});
        record["model_called"] = json!(true);
        let raw = backend.judge(request(&installed, a, b))?;
        decide(&installed.policy, raw.clone(), swap, result)?;
        record["judgements"] = raw;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordering_and_priority() {
        let policy = serde_yaml::from_str(include_str!("../examples/policy.yaml")).unwrap();
        for swap in [false, true] {
            let obs = if swap {
                json!({"A":"red","B":"blue"})
            } else {
                json!({"B":"red","A":"blue"})
            };
            let mut raw = json!({"criteria":[{"criterion":"color","winner":if swap{"A"}else{"B"},"observations":obs},
                {"criterion":"shape","winner":"tie","observations":obs}]});
            let mut result = json!({});
            decide(&policy, raw.clone(), swap, &mut result).unwrap();
            assert_eq!(result["verdict"], "right");
            assert_eq!(result["observations"]["left"], "blue");
            raw["criteria"][1]["winner"] = json!("inconclusive");
            decide(&policy, raw.clone(), swap, &mut result).unwrap();
            assert_eq!(result["verdict"], "inconclusive");
            raw["criteria"][0]["winner"] = json!("tie");
            raw["criteria"][1]["winner"] = json!("tie");
            decide(&policy, raw, swap, &mut result).unwrap();
            assert_eq!(result["verdict"], "tie");
        }
    }
}
