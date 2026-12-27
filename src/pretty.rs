//! Format only the public response, after policy visibility and feedback filtering.
use serde_json::Value;
use std::io::IsTerminal;

fn items(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn list(value: &Value) -> String {
    items(value)
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

const TITLE: &str = "1;36";
const BOLD: &str = "1";
const MUTED: &str = "2";
const GOOD: &str = "1;32";
const BAD: &str = "1;31";
const WARN: &str = "1;33";

pub fn print(result: &Value) {
    let tty = std::io::stdout().is_terminal();
    let color = tty
        && std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM").as_deref() != Ok("dumb");
    let width = if tty { textwrap::termwidth() } else { 80 };
    anstream::println!("{}", Report::render(result, width, color));
}

struct Report {
    lines: Vec<String>,
    width: usize,
    color: bool,
}

impl Report {
    fn render(result: &Value, width: usize, color: bool) -> String {
        let mut out = Self {
            lines: Vec::new(),
            width: width.clamp(24, 88),
            color,
        };
        if let Some(ok) = result["verified"].as_bool() {
            if ok {
                out.line(GOOD, "✓ Evidence verified");
            } else {
                out.line(BAD, "✗ Evidence verification failed");
                out.prose(
                    "  ",
                    &format!("Changed or missing · {}", list(&result["mismatches"])),
                );
            }
            out.line("", format!("  Run state   {}", text(&result["state"])));
        } else if let Some(skills) = result["skills"].as_array() {
            out.line(TITLE, "Agent skills");
            for skill in skills {
                out.section(
                    GOOD,
                    format!(
                        "✓ {}  ·  {}  ·  v{}",
                        text(&skill["name"]),
                        text(&skill["status"]),
                        text(&skill["version"])
                    ),
                );
                out.line("", format!("  {}", text(&skill["destination"])));
            }
        } else if let Some(policy) = result["policy"].as_str() {
            if let Some(verdict) = result["verdict"].as_str() {
                let (style, label) = status(verdict);
                out.line(style, format!("{label}  ·  {policy}"));
                out.feedback(result);
            } else if let Some(project) = result["project"].as_str() {
                out.line(GOOD, format!("✓ Registered  ·  {policy}"));
                out.field("  Project", project);
                let names = list(&result["direct_inputs"]);
                if names.is_empty() {
                    out.line("", "  No files to submit.");
                } else {
                    out.field("  Submit", &names);
                }
            } else {
                out.line(TITLE, format!("Policy  ·  {policy}"));
                out.policy(result);
            }
        }
        if let Some(error) = result.get("error") {
            if !out.lines.is_empty() {
                out.lines.push(String::new());
            }
            out.line(BAD, format!("✗ ERROR  ·  {}", text(&error["code"])));
            out.prose("  ", text(&error["message"]));
        }
        if result.get("run_id").is_some() || result.get("policy_version").is_some() {
            out.line(MUTED, "─".repeat(out.width.min(52)));
            if let Some(id) = result["run_id"].as_str() {
                out.field("Run ID", id);
            }
            if let Some(version) = result["policy_version"].as_str() {
                let suffix = if version.len() > 12 { "…" } else { "" };
                out.line(MUTED, format!("Version   {version:.12}{suffix}"));
            }
        }
        out.lines.join("\n")
    }

    // Only Judge supplies styling. Never pass terminal escapes through from file or model text.
    fn line(&mut self, style: &str, body: impl AsRef<str>) {
        let safe = body.as_ref().replace(char::is_control, "�");
        self.lines.push(if self.color && !style.is_empty() {
            format!("\x1b[{style}m{safe}\x1b[0m")
        } else {
            safe
        });
    }

    fn section(&mut self, style: &str, title: impl AsRef<str>) {
        self.lines.push(String::new());
        self.line(style, title);
    }

    // Keep paths and run IDs intact so they can be copied into another command.
    fn field(&mut self, label: &str, value: &str) {
        let width = if label.starts_with(' ') { 12 } else { 10 };
        if width + value.chars().count() > self.width {
            self.line(BOLD, label);
            self.line("", format!("  {value}"));
        } else {
            self.line("", format!("{label:<width$}{value}"));
        }
    }

    fn prose(&mut self, indent: &str, body: &str) {
        for line in body.lines() {
            let safe = line.replace(char::is_control, " ");
            for row in textwrap::wrap(&safe, self.width - indent.len()) {
                self.lines.push(format!("{indent}{row}"));
            }
        }
    }

    fn policy(&mut self, result: &Value) {
        for (source, heading) in [
            ("direct", "Files to submit"),
            ("policy", "Reference files"),
            ("capture", "Captured by Judge"),
        ] {
            let group: Vec<_> = items(&result["inputs"])
                .iter()
                .filter(|i| i["source"] == source)
                .collect();
            if group.is_empty() {
                if source == "direct" {
                    self.line("", "  No files to submit.");
                }
                continue;
            }
            self.section(TITLE, heading);
            let name_width = group
                .iter()
                .map(|i| text(&i["id"]).len())
                .max()
                .unwrap_or_default();
            for input in group {
                let id = text(&input["id"]);
                if let Some(checks) = input.get("checks") {
                    let limits = limits(checks);
                    if name_width + 4 + limits.chars().count() <= self.width {
                        self.line("", format!("  {id:<name_width$}  {limits}"));
                    } else {
                        self.line(BOLD, format!("  {id}"));
                        self.prose("    ", &limits);
                    }
                } else {
                    self.line("", format!("  {id}"));
                }
            }
        }
        if let Some(reference) = result.get("reference") {
            self.reference(reference);
        }
        let rules = items(&result["criteria"]);
        if rules.is_empty() {
            self.section(MUTED, "No public criteria.");
        } else {
            self.section(TITLE, "Public criteria");
            for (index, rule) in rules.iter().enumerate() {
                if index > 0 {
                    self.lines.push(String::new());
                }
                let names = list(&rule["inputs"]);
                let title = format!("  {}. {}", index + 1, text(&rule["id"]));
                if names.is_empty() {
                    self.line(BOLD, title);
                } else if title.len() + names.len() + 5 <= self.width {
                    self.line(BOLD, format!("{title}  ·  {names}"));
                } else {
                    self.line(BOLD, title);
                    self.prose("     ", &names);
                }
                self.prose("     ", text(&rule["requirement"]));
            }
        }
    }

    fn feedback(&mut self, result: &Value) {
        if let Some(violations) = result["violations"].as_array() {
            self.prose("  ", "File checks failed. The model was skipped.");
            for violation in violations {
                self.section(BOLD, format!("  × {}", text(&violation["input"])));
                self.prose("    ", &fix(violation));
            }
        }
        if let Some(criteria) = result["criteria"].as_array() {
            let passed = criteria.iter().filter(|c| c["verdict"] == "pass").count();
            self.prose(
                "  ",
                &format!(
                    "File checks passed  ·  Criteria {passed}/{}",
                    criteria.len()
                ),
            );
            for rule in criteria {
                let (style, label) = status(text(&rule["verdict"]));
                self.section(style, format!("  {label}  {}", text(&rule["id"])));
                self.prose("    ", text(&rule["observation"]));
            }
        }
        if let Some(criterion) = result["criterion"].as_str() {
            self.prose("  ", &format!("Deciding criterion  ·  {criterion}"));
        }
        if let Some(observation) = result["observation"].as_str() {
            self.prose("  ", observation);
        }
        for (side, label) in [("left", "Left"), ("right", "Right")] {
            if let Some(id) = result[side].as_str() {
                self.lines.push(String::new());
                self.field(&format!("  {label}"), id);
                self.prose("    ", text(&result["observations"][side]));
            }
        }
    }

    fn reference(&mut self, reference: &Value) {
        let format = text(&reference["format"]);
        self.section(
            TITLE,
            format!(
                "{}  ·  {}",
                text(&reference["id"]),
                format.to_ascii_uppercase()
            ),
        );
        let body = text(&reference["text"]);
        match format {
            "png" => {
                self.line("", format!("  {}", text(&reference["path"])));
                self.prose("  ", text(&reference["instruction"]));
            }
            "json" => {
                if let Ok(value) = serde_json::from_str::<Value>(body) {
                    let mut fields = Vec::new();
                    reference_fields(&mut fields, &value, 1, "");
                    for field in fields {
                        self.line("", field);
                    }
                }
            }
            _ => {
                for line in body.lines() {
                    self.line("", format!("  {line}"));
                }
            }
        }
    }
}

fn status(verdict: &str) -> (&'static str, &'static str) {
    match verdict {
        "pass" => (GOOD, "✓ PASS"),
        "fail" => (BAD, "✗ FAIL"),
        "left" => (GOOD, "← LEFT WINS"),
        "right" => (GOOD, "→ RIGHT WINS"),
        "tie" => (TITLE, "= TIE"),
        _ => (WARN, "? INCONCLUSIVE"),
    }
}

fn size(bytes: &Value) -> String {
    let n = bytes.as_u64().unwrap_or_default();
    for (unit, scale) in [("MiB", 1_048_576), ("KiB", 1024)] {
        if n >= scale && n.is_multiple_of(scale) {
            return format!("{} {unit}", n / scale);
        }
    }
    format!("{n} bytes")
}

fn limits(checks: &Value) -> String {
    let mut parts = vec![list(&checks["formats"]).to_ascii_uppercase()];
    if let Some(width) = checks.get("width") {
        parts.push(format!("{width} × {} px", checks["height"]));
        parts.push(
            if checks["alpha"] == "opaque" {
                "opaque"
            } else {
                "transparency allowed"
            }
            .into(),
        );
    }
    parts.push(format!("up to {}", size(&checks["max_bytes"])));
    parts.join("  ·  ")
}

fn fix(violation: &Value) -> String {
    let expected = &violation["expected"];
    match text(&violation["check"]) {
        "dimensions" => format!("Resize the image to {} × {} px.", expected[0], expected[1]),
        "format" => format!(
            "Use {}.",
            list(expected).to_ascii_uppercase().replace(", ", " or ")
        ),
        "max_bytes" => format!("Reduce the file size to {} or less.", size(expected)),
        "alpha" => "Make every pixel opaque.".into(),
        "animation" => "Export a single still image.".into(),
        "decode" => "Export a readable still image.".into(),
        _ => format!("Provide {}.", text(expected)),
    }
}

fn reference_fields(lines: &mut Vec<String>, value: &Value, depth: usize, label: &str) {
    let prefix = format!("{}{label}", "  ".repeat(depth));
    match value {
        Value::Object(map) if !map.is_empty() => {
            if !label.is_empty() {
                lines.push(prefix);
            }
            for (key, child) in map {
                reference_fields(lines, child, depth + usize::from(!label.is_empty()), key);
            }
        }
        Value::Array(values) if !values.is_empty() => {
            if !label.is_empty() {
                lines.push(prefix);
            }
            for child in values {
                reference_fields(lines, child, depth + usize::from(!label.is_empty()), "-");
            }
        }
        Value::Object(_) => lines.push(format!("{prefix}  (empty object)")),
        Value::Array(_) => lines.push(format!("{prefix}  (empty list)")),
        Value::String(s) => lines.push(format!("{prefix}  {s}")),
        _ => lines.push(format!("{prefix}  {value}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wraps_feedback_and_only_styles_trusted_labels() {
        let value = json!({
            "policy": "scene", "policy_version": "0123456789abcdef", "verdict": "fail",
            "criteria": [
                {"id":"lighting", "verdict":"pass", "observation":"Shadows match."},
                {"id":"texture", "verdict":"fail", "observation":"The bridge has a checkerboard where the reference shows stone.\u{1b}[2J"}
            ]
        });
        let plain = Report::render(&value, 40, false);
        assert!(plain.lines().all(|l| l.chars().count() <= 40), "{plain}");
        assert!(plain.contains("Criteria 1/2"));
        let feedback: Vec<_> = plain
            .lines()
            .filter_map(|line| line.strip_prefix("    "))
            .collect();
        assert!(feedback.len() >= 3);
        assert!(
            feedback
                .join(" ")
                .contains("checkerboard where the reference shows stone.")
        );
        assert!(plain.ends_with("0123456789ab…"));
        assert!(!plain.contains('\x1b'));
        let styled = Report::render(&value, 40, true);
        assert!(styled.contains("\x1b[1;31m✗ FAIL"));
        assert!(styled.contains("\x1b[1;32m  ✓ PASS"));
        assert!(!styled.contains("\x1b[2J"));
    }

    #[test]
    fn narrow_policy_view_stacks_image_requirements_and_keeps_exact_limits() {
        let value = json!({"policy":"scene","inputs":[{"source":"direct","id":"candidate",
            "checks":{"formats":["png","jpeg"],"width":512,"height":384,"alpha":"opaque","max_bytes":1048577}
        }],"criteria":[]});
        let report = Report::render(&value, 34, false);
        assert!(report.contains("  candidate\n    PNG, JPEG"));
        assert!(report.contains("1048577 bytes"));
        assert!(
            report.lines().all(|line| line.chars().count() <= 34),
            "{report}"
        );
    }

    #[test]
    fn shows_decisions_and_comparisons_as_terminal_text() {
        let render = |v: &Value| Report::render(v, 80, false);
        let eval = render(
            &json!({"policy":"scene","policy_version":"abc","verdict":"inconclusive",
            "criteria":[{"id":"lighting","verdict":"inconclusive","observation":"Dark\n\u{1b}[2JTry again"}]}),
        );
        assert!(eval.starts_with("? INCONCLUSIVE  ·  scene"));
        assert!(eval.contains("INCONCLUSIVE  lighting\n    Dark\n    "));
        assert!(!eval.contains('\u{1b}'));
        let comparison = render(
            &json!({"policy":"scene","policy_version":"abc","verdict":"right",
            "left":"r1","right":"r2","criterion":"lighting","observations":{"left":"Dark","right":"Clear"}}),
        );
        assert!(comparison.starts_with("→ RIGHT WINS  ·  scene"));
        assert!(comparison.contains("Left      r1\n    Dark"));
        assert!(comparison.contains("Right     r2\n    Clear"));
    }
}
