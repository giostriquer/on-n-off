use std::path::Path;

use serde_json::Value;

use super::{
    parse_timestamp_ms, positive_int, record_key, CopyKeys, Format, LineReader, TokenTotals,
    TranscriptDirs, UsageRecord,
};
use crate::paths::antigravity_cli_root_for;
use crate::provider_catalogue::UsageProvider;

const DEFAULT_MODEL: &str = "antigravity";
const MODEL_CHANGE_PREFIX: &str = "The user changed setting `Model Selection` from ";
const MODEL_CHANGE_SEP: &str = " to ";

pub(super) struct Antigravity;

impl Format for Antigravity {
    fn dirs(&self, home: &Path) -> TranscriptDirs {
        TranscriptDirs::only(antigravity_cli_root_for(home).join("brain"))
    }

    fn accepts_file(&self, name: &str) -> bool {
        name == "transcript.jsonl"
    }

    fn markers(&self) -> &'static [&'static str] {
        &["\"PLANNER_RESPONSE\"", "Model Selection"]
    }

    fn line_reader(&self, path: &Path) -> LineReader {
        let mut state = ScanState {
            session_id: session_id_from_path(path),
            model: String::new(),
        };
        Box::new(move |line| parse_line(line, &mut state))
    }

    fn copy_keys(&self) -> CopyKeys {
        Box::new(record_key)
    }
}

#[derive(Debug, Default)]
struct ScanState {
    session_id: String,
    model: String,
}

fn session_id_from_path(path: &Path) -> String {
    let logs = path.parent();
    let generated = logs.and_then(Path::parent);
    let session = generated.and_then(Path::parent);
    let candidate = if logs.and_then(Path::file_name).and_then(|n| n.to_str()) == Some("logs")
        && generated.and_then(Path::file_name).and_then(|n| n.to_str()) == Some(".system_generated")
    {
        session
    } else {
        logs
    };
    candidate
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string()
}

fn parse_line(line: &str, state: &mut ScanState) -> Option<UsageRecord> {
    let parsed: Value = serde_json::from_str(line).ok()?;
    let obj = parsed.as_object()?;
    let step_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
    if step_type == "USER_INPUT" {
        if let Some(content) = obj.get("content").and_then(Value::as_str) {
            if let Some(model) = extract_model_selection(content) {
                state.model = model;
            }
        }
        return None;
    }
    if step_type != "PLANNER_RESPONSE" {
        return None;
    }
    let timestamp_ms = parse_timestamp_ms(obj.get("created_at")?)?;
    let get = |key: &str| positive_int(obj.get(key).unwrap_or(&Value::Null));
    let output_tokens = get("output_tokens");
    let totals = TokenTotals {
        uncached_input_tokens: get("input_tokens"),
        cached_input_tokens: get("cache_read_tokens"),
        cache_creation_tokens: get("cache_creation_tokens"),
        cache_creation_1h_tokens: 0,
        output_tokens,
        reasoning_tokens: get("thinking_tokens").min(output_tokens),
    };
    if totals.total_tokens() == 0 {
        return None;
    }
    let model = obj
        .get("model")
        .and_then(Value::as_str)
        .map(normalize_model_label)
        .filter(|value| !value.is_empty())
        .or_else(|| (!state.model.is_empty()).then(|| state.model.clone()))
        .unwrap_or_else(|| DEFAULT_MODEL.to_string());
    let copy_key = (!state.session_id.is_empty())
        .then(|| obj.get("step_index").and_then(Value::as_u64))
        .flatten()
        .map(|step| format!("{}:{step}", state.session_id));

    Some(UsageRecord {
        provider: UsageProvider::Antigravity,
        timestamp_ms,
        model,
        session_id: state.session_id.clone(),
        totals,
        reported_cost_usd: None,
        copy_key,
    })
}

fn extract_model_selection(content: &str) -> Option<String> {
    for line in content.lines() {
        let Some(rest) = line.split(MODEL_CHANGE_PREFIX).nth(1) else {
            continue;
        };
        let Some((_, after_to)) = rest.split_once(MODEL_CHANGE_SEP) else {
            continue;
        };
        let raw = after_to
            .split(". ")
            .next()
            .unwrap_or(after_to)
            .trim()
            .trim_end_matches('.');
        let normalized = normalize_model_label(raw);
        if !normalized.is_empty() {
            return Some(normalized);
        }
    }
    None
}

fn normalize_model_label(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_effort = trimmed
        .strip_suffix(')')
        .and_then(|before| before.rsplit_once(" ("))
        .map(|(head, _)| head)
        .unwrap_or(trimmed);
    let mut out = String::with_capacity(without_effort.len());
    let mut last_dash = false;
    for ch in without_effort.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

#[cfg(test)]
mod tests;
