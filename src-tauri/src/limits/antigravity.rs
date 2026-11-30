use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::Value;

use super::json::optional_string;
use super::outcome::{Read, ReadFailure, Unsupported};
use super::window::{QuotaWindow, ResetInstant, Scope, FIVE_HOURS, ONE_WEEK};
use super::{Parsed, DEFAULT_ACCOUNT};
use crate::accounts::native;
use crate::dto::{AgentId, LimitWindowDto, LimitsAccountDto, LimitsCreditsDto, Reading};
use crate::http::RateLimitReset;
use crate::process::{wait_with_deadline, CommandOutcome};

const USAGE_ARGS: [&str; 4] = ["-p", "/usage", "--output-format", "json"];
const CREDITS_ARGS: [&str; 4] = ["-p", "/credits", "--output-format", "json"];
const DEADLINE: Duration = Duration::from_secs(30);
const RATE_LIMIT_BACKOFF_SECS: u64 = 300;
const UNREPORTED: &str = "Antigravity CLI could not report usage.";
const OUTDATED: &str = "Update Antigravity CLI: this version cannot report usage.";

pub(super) fn known_account(_home: &Path) -> Option<LimitsAccountDto> {
    Some(default_account())
}

pub(super) fn antigravity_current(_home: &Path) -> Read {
    read_with(&|| agy_command(), DEADLINE)
}

fn agy_command() -> Command {
    native::cli(AgentId::Antigravity, AgentId::Antigravity.binary_name())
}

fn default_account() -> LimitsAccountDto {
    LimitsAccountDto {
        legacy_id: None,
        id: DEFAULT_ACCOUNT.to_string(),
        label: None,
    }
}

fn read_with(agy: &dyn Fn() -> Command, deadline: Duration) -> Read {
    let answer = read_usage(agy, deadline).map(|windows| {
        let credits = read_credits(agy, deadline);
        Parsed {
            account: Some(default_account()),
            reading: Reading {
                windows,
                credits,
                ..Reading::default()
            },
        }
    });
    Read {
        account: Some(default_account()),
        answer,
    }
}

fn read_usage(
    agy: &dyn Fn() -> Command,
    deadline: Duration,
) -> Result<Vec<LimitWindowDto>, ReadFailure> {
    let (success, stdout, stderr) = run_command(agy, &USAGE_ARGS, deadline)?;
    if !success {
        return Err(classify_failure(&stdout, &stderr));
    }
    let payload = parse_json(&stdout).ok_or_else(|| classify_failure(&stdout, &stderr))?;
    if payload_failed(&payload) {
        return Err(classify_failure(&stdout, &stderr));
    }
    let windows: Vec<LimitWindowDto> = parse_usage(&payload)
        .into_iter()
        .map(QuotaWindow::into_dto)
        .collect();
    if windows.is_empty() {
        return Err(ReadFailure::NoUsage);
    }
    Ok(windows)
}

fn read_credits(agy: &dyn Fn() -> Command, deadline: Duration) -> Option<LimitsCreditsDto> {
    let (true, stdout, _) = run_command(agy, &CREDITS_ARGS, deadline).ok()? else {
        return None;
    };
    let payload = parse_json(&stdout)?;
    if payload_failed(&payload) {
        return None;
    }
    parse_credits(&payload)
}

fn run_command(
    agy: &dyn Fn() -> Command,
    args: &[&str],
    deadline: Duration,
) -> Result<(bool, String, String), ReadFailure> {
    let mut command = prepared(agy(), args);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = command.spawn().map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => ReadFailure::NotInstalled,
        _ => ReadFailure::Unavailable(UNREPORTED.to_string()),
    })?;
    match wait_with_deadline(child, deadline) {
        Ok(CommandOutcome::Exited {
            success,
            stdout,
            stderr,
        }) => Ok((success, stdout, stderr)),
        _ => Err(ReadFailure::Unavailable(UNREPORTED.to_string())),
    }
}

fn prepared(mut command: Command, args: &[&str]) -> Command {
    command
        .args(args)
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .env("AGY_CLI_OSC7501", "off");
    command
}

fn parse_json(stdout: &str) -> Option<Value> {
    if let Ok(value) = serde_json::from_str::<Value>(stdout.trim()) {
        return Some(value);
    }
    stdout
        .lines()
        .rev()
        .find_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
}

fn payload_failed(payload: &Value) -> bool {
    payload
        .get("status")
        .and_then(Value::as_str)
        .is_some_and(|status| !status.eq_ignore_ascii_case("SUCCESS"))
}

fn classify_failure(stdout: &str, stderr: &str) -> ReadFailure {
    let parsed = parse_json(stdout);
    let detail = [
        parsed
            .as_ref()
            .and_then(|value| optional_string(value.get("error"))),
        parsed
            .as_ref()
            .and_then(|value| optional_string(value.get("response"))),
        Some(stderr.trim().to_string()).filter(|text| !text.is_empty()),
        Some(stdout.trim().to_string()).filter(|text| !text.is_empty()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
    .to_ascii_lowercase();

    if detail.contains("gemini_api_key") || detail.contains("api key") || detail.contains("api_key")
    {
        return ReadFailure::Unsupported(Unsupported::ApiKey);
    }
    if detail.contains("not signed in")
        || detail.contains("not logged in")
        || detail.contains("sign in")
        || detail.contains("please login")
        || detail.contains("unauthenticated")
        || detail.contains("no credentials")
    {
        return ReadFailure::SignedOut;
    }
    if detail.contains("rate limit")
        || detail.contains("too many requests")
        || detail.contains("resource_exhausted")
        || detail.contains("429")
    {
        return ReadFailure::RateLimited(RateLimitReset::RetryAfter(RATE_LIMIT_BACKOFF_SECS));
    }
    if detail.contains("unknown flag")
        || detail.contains("flag provided but not defined")
        || detail.contains("unknown command")
    {
        return ReadFailure::Unavailable(OUTDATED.to_string());
    }
    ReadFailure::Unavailable(UNREPORTED.to_string())
}

pub(super) fn parse_usage(payload: &Value) -> Vec<QuotaWindow> {
    let Some(groups) = payload
        .pointer("/command/data/groups")
        .or_else(|| payload.get("groups"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let primary_index = groups.iter().position(is_primary_group).unwrap_or(0);
    let mut windows = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let group_label = group_display_name(optional_string(group.get("name")).as_deref());
        let is_primary = index == primary_index;
        let Some(buckets) = group.get("buckets").and_then(Value::as_array) else {
            continue;
        };
        for bucket in buckets {
            if let Some(window) = parse_bucket(bucket, group_label.as_deref(), is_primary) {
                windows.push(window);
            }
        }
    }
    windows
}

fn is_primary_group(group: &Value) -> bool {
    if optional_string(group.get("name"))
        .is_some_and(|name| name.to_ascii_lowercase().starts_with("gemini"))
    {
        return true;
    }
    group
        .get("buckets")
        .and_then(Value::as_array)
        .is_some_and(|buckets| {
            buckets.iter().any(|bucket| {
                optional_string(bucket.get("id"))
                    .is_some_and(|id| id.to_ascii_lowercase().starts_with("gemini-"))
            })
        })
}

fn group_display_name(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_models = strip_models_suffix(trimmed).trim();
    if without_models.is_empty() {
        return None;
    }
    Some(without_models.replace(" and ", " & "))
}

fn strip_models_suffix(text: &str) -> &str {
    for suffix in [" Models", " models", " Model", " model"] {
        if let Some(stripped) = text.strip_suffix(suffix) {
            return stripped;
        }
    }
    text
}

fn parse_bucket(
    bucket: &Value,
    group_label: Option<&str>,
    is_primary: bool,
) -> Option<QuotaWindow> {
    let remaining = bucket
        .get("remaining_fraction")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())?;
    let used_percent = (1.0 - remaining) * 100.0;
    let window_key = optional_string(bucket.get("window"));
    let id = optional_string(bucket.get("id")).or_else(|| window_key.clone())?;
    let length = window_key.as_deref().and_then(parse_window_length);
    let reset = optional_string(bucket.get("reset_time"))
        .and_then(|text| ResetInstant::parse(&text))
        .filter(|instant| instant.at().as_second() > 0);
    let scope = match (is_primary, group_label) {
        (true, Some(name)) => Scope::Primary(name.to_string()),
        (true, None) => Scope::AllModels,
        (false, Some(name)) => Scope::Model(name.to_string()),
        (false, None) => Scope::Model(id.clone()),
    };
    Some(QuotaWindow {
        id,
        scope,
        role: None,
        cycle_starts_on_first_message: true,
        length,
        used_percent,
        reset,
    })
}

fn parse_window_length(window: &str) -> Option<Duration> {
    let lower = window.trim().to_ascii_lowercase();
    match lower.as_str() {
        "weekly" | "week" | "7d" => Some(ONE_WEEK),
        "5h" | "session" => Some(FIVE_HOURS),
        other => {
            if let Some(hours) = other.strip_suffix('h').and_then(|n| n.parse::<u64>().ok()) {
                (hours > 0).then(|| Duration::from_secs(hours * 3600))
            } else if let Some(minutes) =
                other.strip_suffix('m').and_then(|n| n.parse::<u64>().ok())
            {
                (minutes > 0).then(|| Duration::from_secs(minutes * 60))
            } else if let Some(days) = other.strip_suffix('d').and_then(|n| n.parse::<u64>().ok()) {
                (days > 0).then(|| Duration::from_secs(days * 24 * 3600))
            } else {
                None
            }
        }
    }
}

pub(super) fn parse_credits(payload: &Value) -> Option<LimitsCreditsDto> {
    let remaining = payload
        .pointer("/command/data/remaining_credits")
        .or_else(|| payload.get("remaining_credits"))
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value > 0.0)?;
    let balance = if remaining.fract() == 0.0 {
        format!("{}", remaining as u64)
    } else {
        format!("{remaining:.2}")
    };
    Some(LimitsCreditsDto {
        balance,
        unlimited: false,
    })
}

#[cfg(test)]
mod tests;
