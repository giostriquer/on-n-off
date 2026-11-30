use super::*;
use crate::cli_stub::CliStub;
use crate::dto::LimitWindowKind;
use crate::paths::scratch_dir;
use serde_json::json;
use std::fs;

fn sample_usage_payload() -> Value {
    json!({
        "conversation_id": "",
        "status": "SUCCESS",
        "duration_seconds": 0,
        "num_turns": 0,
        "command": {
            "name": "usage",
            "data": {
                "groups": [
                    {
                        "name": "Gemini Models",
                        "buckets": [
                            {
                                "id": "gemini-weekly",
                                "name": "Weekly Limit Remaining",
                                "window": "weekly",
                                "remaining_fraction": 0.88,
                                "reset_time": "2026-12-06T20:18:04Z"
                            },
                            {
                                "id": "gemini-5h",
                                "name": "Five Hour Limit Remaining",
                                "window": "5h",
                                "remaining_fraction": 0.65,
                                "reset_time": "2026-11-30T01:18:04Z"
                            }
                        ]
                    },
                    {
                        "name": "Claude and GPT models",
                        "buckets": [
                            {
                                "id": "3p-weekly",
                                "name": "Weekly Limit Remaining",
                                "window": "weekly",
                                "remaining_fraction": 1,
                                "reset_time": "1970-01-01T00:00:00Z"
                            },
                            {
                                "id": "3p-5h",
                                "name": "Five Hour Limit Remaining",
                                "window": "5h",
                                "remaining_fraction": 1,
                                "reset_time": "1970-01-01T00:00:00Z"
                            }
                        ]
                    }
                ]
            }
        }
    })
}

#[test]
fn parses_gemini_primary_and_third_party_model_groups() {
    let windows: Vec<LimitWindowDto> = parse_usage(&sample_usage_payload())
        .into_iter()
        .map(QuotaWindow::into_dto)
        .collect();
    assert_eq!(windows.len(), 4);

    assert_eq!(windows[0].id, "gemini-weekly");
    assert_eq!(windows[0].kind, LimitWindowKind::Weekly);
    assert_eq!(windows[0].label, "Weekly · Gemini");
    assert!((windows[0].used_percent - 12.0).abs() < 1e-6);
    assert_eq!(
        windows[0].resets_at.as_deref(),
        Some("2026-12-06T20:18:04.000Z")
    );
    assert!(!windows[0].starts_on_first_message);

    assert_eq!(windows[1].id, "gemini-5h");
    assert_eq!(windows[1].kind, LimitWindowKind::Session);
    assert_eq!(windows[1].label, "5 hour · Gemini");
    assert!((windows[1].used_percent - 35.0).abs() < 1e-6);
    assert_eq!(
        windows[1].resets_at.as_deref(),
        Some("2026-11-30T01:18:04.000Z")
    );
    assert!(!windows[1].starts_on_first_message);

    assert_eq!(windows[2].id, "3p-weekly");
    assert_eq!(windows[2].kind, LimitWindowKind::Model);
    assert_eq!(windows[2].label, "Weekly · Claude & GPT");
    assert_eq!(windows[2].used_percent, 0.0);
    assert_eq!(windows[2].resets_at, None);
    assert!(windows[2].starts_on_first_message);

    assert_eq!(windows[3].id, "3p-5h");
    assert_eq!(windows[3].kind, LimitWindowKind::Model);
    assert_eq!(windows[3].label, "5 hour · Claude & GPT");
    assert_eq!(windows[3].used_percent, 0.0);
    assert_eq!(windows[3].resets_at, None);
    assert!(windows[3].starts_on_first_message);
}

#[test]
fn parses_positive_credits_and_ignores_zero() {
    let zero = json!({"status": "SUCCESS", "command": {"name": "credits", "data": {"remaining_credits": 0}}});
    assert_eq!(parse_credits(&zero), None);

    let whole = json!({"status": "SUCCESS", "command": {"name": "credits", "data": {"remaining_credits": 1500}}});
    assert_eq!(
        parse_credits(&whole),
        Some(LimitsCreditsDto {
            balance: "1500".into(),
            unlimited: false
        })
    );
}

#[test]
fn classifies_api_key_signed_out_rate_limited_and_outdated_failures() {
    assert_eq!(
        classify_failure(
            r#"{"status":"ERROR","error":"Usage is unavailable when connected with GEMINI_API_KEY"}"#,
            ""
        ),
        ReadFailure::Unsupported(Unsupported::ApiKey)
    );
    assert_eq!(
        classify_failure("", "Error: not signed in. Please sign in first."),
        ReadFailure::SignedOut
    );
    assert_eq!(
        classify_failure("", "RESOURCE_EXHAUSTED: rate limit exceeded"),
        ReadFailure::RateLimited(RateLimitReset::RetryAfter(RATE_LIMIT_BACKOFF_SECS))
    );
    assert_eq!(
        classify_failure("", "flag provided but not defined: -output-format"),
        ReadFailure::Unavailable(OUTDATED.into())
    );
    assert_eq!(
        classify_failure("", "unexpected failure"),
        ReadFailure::Unavailable(UNREPORTED.into())
    );
}

#[test]
fn missing_binary_reports_not_installed() {
    let dir = scratch_dir("agy-limits-missing");
    let missing = dir.join("no-such-agy");
    let read = read_with(&|| Command::new(&missing), DEADLINE);
    assert_eq!(read.answer, Err(ReadFailure::NotInstalled));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn reads_usage_from_cli_stub() {
    let dir = scratch_dir("agy-limits-ok");
    fs::write(
        dir.join("usage.json"),
        serde_json::to_string(&sample_usage_payload()).unwrap(),
    )
    .unwrap();
    let stub = CliStub::new("agy").stdout_file("usage.json").write(&dir);
    let read = read_with(&|| Command::new(&stub), DEADLINE);
    let parsed = read.answer.expect("usage read");
    assert_eq!(
        parsed.account.as_ref().map(|account| account.id.as_str()),
        Some(DEFAULT_ACCOUNT)
    );
    assert_eq!(parsed.reading.windows.len(), 4);
    assert_eq!(parsed.reading.credits, None);
    let _ = fs::remove_dir_all(&dir);
}
