//! Single-turn text and image requests. Endpoints and credential names are owned by
//! Judge, never selected by a submitted file or supplied as a policy URL.
use crate::{Error, Request, policy::Backend};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{env, time::Duration};

struct Call {
    kind: Backend,
    url: String,
    body: Value,
    timeout: Duration,
}

pub fn judge(request: Request<'_>) -> Result<Value, Error> {
    let key = match request.policy.model.backend {
        Backend::OpenaiApi => env::var("OPENAI_API_KEY"),
        Backend::AnthropicApi => env::var("ANTHROPIC_API_KEY"),
        Backend::GoogleApi => env::var("GEMINI_API_KEY").or_else(|_| env::var("GOOGLE_API_KEY")),
        _ => return Err(Error::Unsupported),
    }
    .map_err(|_| Error::ProviderAuth)?;
    Call::new(&request)?.send(&key)
}

pub fn anthropic_content(request: &Request<'_>) -> Vec<Value> {
    let mut parts: Vec<_> = request.images.iter().map(|png|
        json!({"type":"image","source":{"type":"base64","media_type":"image/png","data":STANDARD.encode(png)}})
    ).collect();
    parts.push(json!({"type":"text","text":request.user_input}));
    parts
}

impl Call {
    fn new(r: &Request<'_>) -> Result<Self, Error> {
        let m = &r.policy.model;
        let effort = &m.reasoning;
        let (url, body) = match m.backend {
            Backend::OpenaiApi => {
                let mut parts: Vec<_> = r.images.iter().map(|png| json!({
                    "type":"input_image","image_url":format!("data:image/png;base64,{}",STANDARD.encode(png)), "detail":"high"
                })).collect();
                parts.push(json!({"type":"input_text","text":r.user_input}));
                let mut body = json!({
                    "model":m.name, "store":false,
                    "instructions":r.instructions,
                    "input":[{"role":"user","content":parts}],
                    "text":{"format":{"type":"json_schema","name":"judgement","strict":true,"schema":r.schema}}
                });
                if effort != "default" {
                    body["reasoning"] = json!({"effort":effort});
                }
                ("https://api.openai.com/v1/responses".to_owned(), body)
            }
            Backend::AnthropicApi => {
                let mut body = json!({
                    "model":m.name,"max_tokens":8192,
                    "system":r.instructions,
                    "messages":[{"role":"user","content":anthropic_content(r)}],
                    "output_config":{"format":{"type":"json_schema","schema":r.schema}}
                });
                if effort != "default" {
                    body["output_config"]["effort"] = json!(effort);
                }
                ("https://api.anthropic.com/v1/messages".to_owned(), body)
            }
            Backend::GoogleApi => {
                let mut parts: Vec<_> = r.images.iter().map(|png|
                    json!({"inlineData":{"mimeType":"image/png","data":STANDARD.encode(png)}})
                ).collect();
                parts.push(json!({"text":r.user_input}));
                let mut body = json!({
                    "systemInstruction":{"parts":[{"text":r.instructions}]},
                    "contents":[{"role":"user","parts":parts}],
                    "generationConfig":{"responseMimeType":"application/json","responseJsonSchema":r.schema}
                });
                if effort != "default" {
                    body["generationConfig"]["thinkingConfig"] =
                        json!({"thinkingLevel":effort.to_ascii_uppercase()});
                }
                (
                    format!(
                        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
                        m.name
                    ),
                    body,
                )
            }
            _ => return Err(Error::Unsupported),
        };
        Ok(Self {
            kind: m.backend,
            url,
            body,
            timeout: Duration::from_secs(m.timeout_seconds),
        })
    }

    fn send(&self, key: &str) -> Result<Value, Error> {
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::ProviderAuth);
        }
        let config = ureq::Agent::config_builder()
            .https_only(!cfg!(test))
            .max_redirects(0)
            .proxy(None)
            .timeout_global(Some(self.timeout))
            .build();
        let agent = ureq::Agent::new_with_config(config);
        let post = agent
            .post(self.url.as_str())
            .header("content-type", "application/json");
        let post = match self.kind {
            Backend::OpenaiApi => post.header("authorization", format!("Bearer {key}")),
            Backend::AnthropicApi => post
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01"),
            Backend::GoogleApi => post.header("x-goog-api-key", key),
            _ => return Err(Error::Unsupported),
        };
        let mut response = post.send(self.body.to_string()).map_err(transport_error)?;
        if !response.status().is_success() {
            return Err(Error::Backend);
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(4 * 1024 * 1024)
            .read_to_vec()
            .map_err(transport_error)?;
        let envelope = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
        parse(self.kind, &envelope)
    }
}

fn transport_error(err: ureq::Error) -> Error {
    // Don't propagate raw HTTP errors, headers, request URLs or provider messages.
    match err {
        ureq::Error::Timeout(_) | ureq::Error::StatusCode(408 | 504) => Error::Timeout,
        ureq::Error::StatusCode(401 | 403) => Error::ProviderAuth,
        ureq::Error::StatusCode(429) => Error::RateLimit,
        ureq::Error::BodyExceedsLimit(_) => Error::InvalidResponse,
        _ => Error::Backend,
    }
}

fn array(v: &Value) -> Result<&[Value], Error> {
    v.as_array()
        .map(Vec::as_slice)
        .ok_or(Error::InvalidResponse)
}

fn one<'a>(mut parts: impl Iterator<Item = &'a Value>) -> Result<&'a Value, Error> {
    let result = parts.next().ok_or(Error::InvalidResponse)?;
    if parts.next().is_some() {
        return Err(Error::InvalidResponse);
    }
    Ok(result)
}

fn parse(kind: Backend, data: &Value) -> Result<Value, Error> {
    if !data["error"].is_null() {
        return Err(Error::Backend);
    }
    let part = match kind {
        Backend::OpenaiApi if data["status"] == "completed" => {
            let msg = one(array(&data["output"])?
                .iter()
                .filter(|v| v["type"] != "reasoning"))?;
            let part = one(array(&msg["content"])?.iter())?;
            if msg["type"] != "message" || part["type"] != "output_text" {
                return Err(Error::InvalidResponse);
            }
            part
        }
        Backend::AnthropicApi if data["stop_reason"] == "end_turn" => {
            let part = one(array(&data["content"])?
                .iter()
                .filter(|v| v["type"] != "thinking" && v["type"] != "redacted_thinking"))?;
            if part["type"] != "text" {
                return Err(Error::InvalidResponse);
            }
            part
        }
        Backend::GoogleApi => {
            let candidate = one(array(&data["candidates"])?.iter())?;
            if candidate["finishReason"] != "STOP"
                || !data["promptFeedback"]["blockReason"].is_null()
            {
                return Err(Error::InvalidResponse);
            }
            one(array(&candidate["content"]["parts"])?
                .iter()
                .filter(|v| v["thought"] != true))?
        }
        _ => return Err(Error::InvalidResponse),
    };
    serde_json::from_str(part["text"].as_str().ok_or(Error::InvalidResponse)?)
        .map_err(|_| Error::InvalidResponse)
}

#[cfg(test)]
#[path = "api_tests.rs"]
mod tests;
