use super::test_support::*;
use super::*;
use crate::dto::{AgentId, UsageCostSource, UsagePricingStatus, UsageSourceStatus};
use crate::paths::scratch_dir;
use crate::usage::files::testing::{
    cached_record_count, reset_scan_cache_decode_count, reset_transcript_parse_count,
    scan_cache_decode_count, summary_cache_path_for, transcript_parse_count,
    USAGE_SCAN_CACHE_VERSION, USAGE_SOURCE_INDEX_VERSION, USAGE_SUMMARY_CACHE_VERSION,
};
use crate::usage::files::Step;
use crate::usage::pricing;

mod cache;
mod dto;
mod history;
mod window;

#[test]
fn cached_summary_is_invalidated_when_transcript_is_appended() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-summary-append");
    write_claude_transcript(&home);

    let initial = read_offline(&home, august_input(false));
    assert!(!initial.cache_hit);
    assert_eq!(initial.buckets[0].totals.output_tokens, 20);

    append_claude_record(&home, "msg_2", 25);
    let refreshed = read_offline(&home, august_input(false));
    assert!(!refreshed.cache_hit);
    assert_eq!(output_tokens(&refreshed), 45);

    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn cached_summary_is_invalidated_when_transcript_is_created() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-summary-create");
    std::fs::create_dir_all(home.join(".claude").join("projects")).unwrap();
    let initial = read_offline(&home, august_input(false));
    assert!(initial.buckets.is_empty());

    write_single_claude_record(&home, "created.jsonl", "2026-08-07T04:05:13.944Z", 20);
    let refreshed = read_offline(&home, august_input(false));
    assert!(!refreshed.cache_hit);
    assert_eq!(output_tokens(&refreshed), 20);

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn cached_summary_is_invalidated_by_same_size_rewrite() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-summary-rewrite");
    let path = write_single_claude_record(&home, "rewrite.jsonl", "2026-08-07T04:05:13.944Z", 20);
    let initial = read_offline(&home, august_input(false));
    assert_eq!(output_tokens(&initial), 20);
    let original_size = std::fs::metadata(&path).unwrap().len();

    std::thread::sleep(std::time::Duration::from_millis(20));
    write_single_claude_record(&home, "rewrite.jsonl", "2026-08-07T04:05:13.944Z", 25);
    assert_eq!(std::fs::metadata(path).unwrap().len(), original_size);
    let refreshed = read_offline(&home, august_input(false));
    assert!(!refreshed.cache_hit);
    assert_eq!(output_tokens(&refreshed), 25);

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn cached_summary_is_invalidated_when_transcript_is_deleted() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-summary-delete");
    let path = write_single_claude_record(&home, "delete.jsonl", "2026-08-07T04:05:13.944Z", 20);
    let initial = read_offline(&home, august_input(false));
    assert_eq!(output_tokens(&initial), 20);

    std::fs::remove_file(path).unwrap();
    let refreshed = read_offline(&home, august_input(false));
    assert!(!refreshed.cache_hit);
    assert!(refreshed.buckets.is_empty());

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn cached_summary_survives_disjoint_window_change() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-summary-disjoint");
    write_single_claude_record(&home, "july.jsonl", "2026-07-07T04:05:13.944Z", 10);
    let august_path =
        write_single_claude_record(&home, "august.jsonl", "2026-08-07T04:05:13.944Z", 20);
    let july_input = || day_input("2026-07-01", "2026-07-31", false);
    let initial = read_offline(&home, july_input());
    assert_eq!(output_tokens(&initial), 10);

    std::thread::sleep(std::time::Duration::from_millis(20));
    let mut august = std::fs::read_to_string(&august_path).unwrap();
    august.push_str(
        &serde_json::json!({
            "type": "assistant",
            "timestamp": "2026-08-08T04:05:13.944Z",
            "sessionId": "sess-claude",
            "message": {
                "id": "august-2",
                "model": "claude-fable-5",
                "usage": { "input_tokens": 1, "output_tokens": 25 }
            }
        })
        .to_string(),
    );
    august.push('\n');
    std::fs::write(august_path, august).unwrap();

    let unchanged = read_offline(&home, july_input());
    assert!(unchanged.cache_hit);
    assert_eq!(output_tokens(&unchanged), 10);

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn corrupt_summary_cache_is_rebuilt() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-summary-corrupt");
    write_claude_transcript(&home);
    read_offline(&home, august_input(false));
    let summary_path = summary_cache_path_for(&home);
    std::fs::write(&summary_path, "{partial").unwrap();

    let rebuilt = read_offline(&home, august_input(false));
    assert!(!rebuilt.cache_hit);
    assert_eq!(output_tokens(&rebuilt), 20);
    assert!(serde_json::from_str::<serde_json::Value>(
        &std::fs::read_to_string(summary_path).unwrap()
    )
    .is_ok());

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn incompatible_and_partial_cache_documents_rebuild_together() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-summary-cache-migration");
    write_claude_transcript(&home);
    let cache_root = home.join(".on-n-off");
    std::fs::create_dir_all(&cache_root).unwrap();
    std::fs::write(
        cache_root.join("usage-scan-cache.json"),
        r#"{"version":1,"models":[],"sessions":[],"files":{}}"#,
    )
    .unwrap();
    std::fs::write(
        cache_root.join("usage-source-index.json"),
        r#"{"version":1,"generation":99,"entries":{}}"#,
    )
    .unwrap();
    std::fs::write(
        cache_root.join("usage-summary-cache.json"),
        r#"{"version":1,"entries":[]}"#,
    )
    .unwrap();

    let migrated = read_offline(&home, august_input(false));
    assert!(!migrated.cache_hit);
    assert_eq!(output_tokens(&migrated), 20);
    for (cache_name, expected_version) in [
        ("usage-source-index.json", USAGE_SOURCE_INDEX_VERSION),
        ("usage-scan-cache.json", USAGE_SCAN_CACHE_VERSION),
        ("usage-summary-cache.json", USAGE_SUMMARY_CACHE_VERSION),
    ] {
        let document: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(cache_root.join(cache_name)).unwrap())
                .unwrap();
        assert_eq!(
            document["version"].as_u64(),
            Some(u64::from(expected_version))
        );
    }

    for cache_name in [
        "usage-source-index.json",
        "usage-scan-cache.json",
        "usage-summary-cache.json",
    ] {
        std::fs::write(cache_root.join(cache_name), "{partial").unwrap();
    }
    let rebuilt = read_offline(&home, august_input(false));
    assert!(!rebuilt.cache_hit);
    assert_eq!(output_tokens(&rebuilt), 20);

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn older_generation_cannot_overwrite_newer_summary() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-summary-concurrent");
    write_claude_transcript(&home);

    let older_home = home.clone();
    let older = paused_before(Step::Store, move || {
        read_offline(&older_home, august_input(true))
    });

    append_claude_record(&home, "msg_2", 25);
    let newer = read_offline(&home, august_input(false));
    assert_eq!(output_tokens(&newer), 45);

    let older = older.resume();
    assert_eq!(output_tokens(&older), 20);
    let final_hit = read_offline(&home, august_input(false));
    assert!(final_hit.cache_hit);
    assert_eq!(output_tokens(&final_hit), 45);
    for cache_name in [
        "usage-source-index.json",
        "usage-scan-cache.json",
        "usage-summary-cache.json",
    ] {
        let raw = std::fs::read_to_string(home.join(".on-n-off").join(cache_name)).unwrap();
        assert!(serde_json::from_str::<serde_json::Value>(&raw).is_ok());
    }

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn cache_write_failures_do_not_fail_correct_summary() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-summary-write-failure");
    write_claude_transcript(&home);
    std::fs::write(home.join(".on-n-off"), "blocks cache directory").unwrap();

    let summary = read_offline(&home, august_input(false));
    assert!(!summary.cache_hit);
    assert_eq!(output_tokens(&summary), 20);

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn archived_codex_sessions_still_count() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-archived-codex");
    let codex = home.join(".codex");
    write_codex_rollout(
        &codex.join("sessions").join("2026").join("08").join("07"),
        "rollout-live.jsonl",
        "session-live",
        20,
    );
    write_codex_rollout(
        &codex.join("archived_sessions"),
        "rollout-archived.jsonl",
        "session-archived",
        30,
    );

    let summary = read_offline(&home, august_input(false));

    let codex_output: u64 = summary
        .buckets
        .iter()
        .filter(|bucket| bucket.provider == AgentId::Codex)
        .map(|bucket| bucket.totals.output_tokens)
        .sum();
    assert_eq!(codex_output, 50);
    let sources: Vec<_> = summary
        .sources
        .iter()
        .filter(|source| source.provider == AgentId::Codex)
        .collect();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].status, UsageSourceStatus::Ok);
    assert_eq!(sources[0].scanned_files, 2);
    assert_eq!(sources[0].distinct_sessions, 2);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_codex_home_with_only_archived_sessions_still_reports_codex() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-archived-only");
    write_codex_rollout(
        &home.join(".codex").join("archived_sessions"),
        "rollout-archived.jsonl",
        "session-archived",
        30,
    );

    let summary = read_offline(&home, august_input(false));

    let codex = summary
        .sources
        .iter()
        .find(|source| source.provider == AgentId::Codex)
        .unwrap();
    assert_eq!(codex.status, UsageSourceStatus::Ok);
    assert_eq!(codex.scanned_files, 1);
    assert_eq!(output_tokens(&summary), 30);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_codex_rollout_listed_under_both_roots_counts_once() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-archived-twice");
    let codex = home.join(".codex");
    for dir in [
        codex.join("sessions").join("2026").join("08").join("07"),
        codex.join("archived_sessions"),
    ] {
        write_codex_rollout(&dir, "rollout-moved.jsonl", "session-moved", 20);
    }

    let summary = read_offline(&home, august_input(false));

    assert_eq!(output_tokens(&summary), 20);
    let codex_source = summary
        .sources
        .iter()
        .find(|source| source.provider == AgentId::Codex)
        .unwrap();
    assert_eq!(codex_source.distinct_sessions, 1);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_message_counted_outside_the_window_adds_no_session() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-session-follows-copy");
    let usage = |output: u64| {
        serde_json::json!({
            "input_tokens": 1,
            "cache_creation_input_tokens": 0,
            "cache_read_input_tokens": 0,
            "output_tokens": output
        })
    };
    write_claude_lines(
        &home,
        "1-resumed.jsonl",
        &[claude_usage_line(
            "msg_edge",
            "resumed",
            "2026-08-31T23:59:59.500Z",
            usage(1),
        )],
    );
    write_claude_lines(
        &home,
        "2-original.jsonl",
        &[claude_usage_line(
            "msg_edge",
            "original",
            "2026-09-01T00:00:03.000Z",
            usage(50),
        )],
    );

    let summary = read_offline(&home, august_input(false));

    assert!(summary.buckets.is_empty(), "{:?}", summary.buckets);
    let claude = summary
        .sources
        .iter()
        .find(|source| source.provider == AgentId::Claude)
        .unwrap();
    assert_eq!(claude.distinct_sessions, 0);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn one_hour_cache_writes_are_priced_the_same_fresh_and_from_the_scan_cache() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-one-hour-writes");
    write_claude_lines(
        &home,
        "session.jsonl",
        &[claude_usage_line(
            "msg_1",
            "sess",
            "2026-08-07T04:05:13.944Z",
            serde_json::json!({
                "input_tokens": 0,
                "cache_creation_input_tokens": 1000,
                "cache_read_input_tokens": 0,
                "output_tokens": 10,
                "cache_creation": {
                    "ephemeral_5m_input_tokens": 600,
                    "ephemeral_1h_input_tokens": 400
                }
            }),
        )],
    );
    let rates = serde_json::json!({
        "claude-fable-5": {
            "input_cost_per_token": 1e-5,
            "output_cost_per_token": 5e-5,
            "cache_read_input_token_cost": 1e-6,
            "cache_creation_input_token_cost": 1.25e-5,
            "cache_creation_input_token_cost_above_1hr": 2e-5
        }
    });
    let expected = 600.0 * 1.25e-5 + 400.0 * 2e-5 + 10.0 * 5e-5;

    for force in [false, true] {
        let summary = pricing::with_test_fetch(Some(rates.clone()), || {
            read_summary_in(&home, august_input(force))
        })
        .unwrap();
        assert_eq!(summary.buckets.len(), 1);
        assert!(
            (summary.buckets[0].cost_usd - expected).abs() < 1e-12,
            "force={force}: {}",
            summary.buckets[0].cost_usd
        );
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn muse_sessions_feed_the_summary() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-muse");
    let session_dir = crate::paths::muse_data_for(&home)
        .join("sessions")
        .join("2026")
        .join("08")
        .join("07")
        .join("01acme-session");
    std::fs::create_dir_all(&session_dir).unwrap();
    let line = serde_json::json!({
        "id": "01acme-line",
        "stream": {"kind": "session", "id": "01acme-session"},
        "recorded_at": at("2026-08-07T04:05:13Z") * 1_000,
        "payload": {"event": {
            "kind": "model_completed",
            "model": "muse-acme-1.0",
            "usage": {
                "input_tokens": 1000, "output_tokens": 100,
                "cache_read_tokens": 250, "cache_write_tokens": 0, "reasoning_tokens": 10
            }
        }}
    });
    let transcript = session_dir.join("session.jsonl");
    std::fs::write(&transcript, format!("{line}\n")).unwrap();
    set_mtime(&transcript, "2026-08-07T05:00:00Z");

    let summary = read_offline(&home, august_input(false));
    let bucket = summary
        .buckets
        .iter()
        .find(|bucket| bucket.provider == AgentId::Muse)
        .expect("a muse bucket");
    assert_eq!(bucket.model, "muse-acme-1.0");
    assert_eq!(bucket.totals.uncached_input_tokens, 750);
    assert_eq!(bucket.totals.cached_input_tokens, 250);
    assert_eq!(bucket.totals.output_tokens, 100);
    assert_eq!(bucket.sessions, 1);
    let source = summary
        .sources
        .iter()
        .find(|source| source.provider == AgentId::Muse)
        .expect("a muse source");
    assert_eq!(source.status, UsageSourceStatus::Ok);
    assert_eq!(source.scanned_files, 1);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn antigravity_sessions_feed_the_summary_and_skip_full_copy() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-antigravity");
    let logs = crate::paths::antigravity_cli_root_for(&home)
        .join("brain")
        .join("acme-conv-1")
        .join(".system_generated")
        .join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    let lines = [
        serde_json::json!({
            "step_index": 0,
            "type": "USER_INPUT",
            "created_at": "2026-08-07T04:05:10Z",
            "content": "<USER_SETTINGS_CHANGE>\nThe user changed setting `Model Selection` from None to Gemini 2.5 Pro (High).\n</USER_SETTINGS_CHANGE>\nhello"
        }),
        serde_json::json!({
            "step_index": 1,
            "type": "PLANNER_RESPONSE",
            "created_at": "2026-08-07T04:05:13Z",
            "input_tokens": 300,
            "cache_read_tokens": 1000,
            "output_tokens": 120,
            "thinking_tokens": 40
        }),
    ];
    let body: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let transcript = logs.join("transcript.jsonl");
    let full = logs.join("transcript_full.jsonl");
    std::fs::write(&transcript, &body).unwrap();
    std::fs::write(&full, &body).unwrap();
    set_mtime(&transcript, "2026-08-07T05:00:00Z");
    set_mtime(&full, "2026-08-07T05:00:00Z");

    let summary = read_offline(&home, august_input(false));
    let bucket = summary
        .buckets
        .iter()
        .find(|bucket| bucket.provider == AgentId::Antigravity)
        .expect("an antigravity bucket");
    assert_eq!(bucket.model, "gemini-2.5-pro");
    assert_eq!(bucket.totals.uncached_input_tokens, 300);
    assert_eq!(bucket.totals.cached_input_tokens, 1000);
    assert_eq!(bucket.totals.output_tokens, 120);
    assert_eq!(bucket.totals.reasoning_tokens, 40);
    assert_eq!(bucket.sessions, 1);
    let source = summary
        .sources
        .iter()
        .find(|source| source.provider == AgentId::Antigravity)
        .expect("an antigravity source");
    assert_eq!(source.status, UsageSourceStatus::Ok);
    assert_eq!(source.scanned_files, 1);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn missing_dirs_report_missing_sources() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-missing");
    let summary = read_offline(&home, august_input(false));
    assert_eq!(
        summary
            .sources
            .iter()
            .map(|source| source.provider)
            .collect::<Vec<_>>(),
        [
            AgentId::Claude,
            AgentId::Codex,
            AgentId::Antigravity,
            AgentId::Muse
        ]
    );
    assert!(summary
        .sources
        .iter()
        .all(|s| s.status == UsageSourceStatus::Missing));
    assert!(summary.buckets.is_empty());
    assert_eq!(summary.pricing.status, UsagePricingStatus::Unavailable);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn cached_missing_source_tracks_empty_root_creation_and_removal() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-root-presence");

    let missing = read_offline(&home, august_input(false));
    assert_eq!(
        missing
            .sources
            .iter()
            .find(|source| source.provider == AgentId::Claude)
            .unwrap()
            .status,
        UsageSourceStatus::Missing
    );
    let cached_missing = read_offline(&home, august_input(false));
    assert!(cached_missing.cache_hit);

    std::fs::create_dir_all(home.join(".claude").join("projects")).unwrap();
    let present = read_offline(&home, august_input(false));
    assert!(!present.cache_hit);
    assert_eq!(
        present
            .sources
            .iter()
            .find(|source| source.provider == AgentId::Claude)
            .unwrap()
            .status,
        UsageSourceStatus::Ok
    );

    std::fs::remove_dir_all(home.join(".claude")).unwrap();
    let missing_again = read_offline(&home, august_input(false));
    assert!(!missing_again.cache_hit);
    assert_eq!(
        missing_again
            .sources
            .iter()
            .find(|source| source.provider == AgentId::Claude)
            .unwrap()
            .status,
        UsageSourceStatus::Missing
    );

    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn retained_history_repeated_full_time_reparses_zero_unchanged_files() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-retained-history-repeat");
    let old_path = write_single_claude_record(&home, "old.jsonl", "2025-01-07T04:05:13.944Z", 10);
    age_file(&old_path);
    write_single_claude_record(&home, "recent.jsonl", "2026-08-07T04:05:13.944Z", 20);

    let initial = read_offline(&home, full_time_input(true));
    assert_eq!(output_tokens(&initial), 30);
    reset_transcript_parse_count();

    let repeated = read_offline(&home, full_time_input(true));
    assert_eq!(output_tokens(&repeated), 30);
    assert_eq!(transcript_parse_count(), 0);

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn retained_history_unchanged_summary_hit_decodes_zero_scan_cache_records() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-retained-history-fast-hit");
    let old_path = write_single_claude_record(&home, "old.jsonl", "2025-01-07T04:05:13.944Z", 10);
    age_file(&old_path);
    write_single_claude_record(&home, "recent.jsonl", "2026-08-07T04:05:13.944Z", 20);

    let initial = read_offline(&home, august_input(false));
    assert!(!initial.cache_hit);
    assert_eq!(
        claude_scanned_files(&initial),
        1,
        "the aged file is outside August"
    );
    reset_scan_cache_decode_count();

    let cached = read_offline(&home, august_input(false));
    assert!(cached.cache_hit);
    assert_eq!(scan_cache_decode_count(), 0);

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn retained_history_recent_window_keeps_old_live_cached_records() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-retained-history-recent");
    let old_path = write_single_claude_record(&home, "old.jsonl", "2025-01-07T04:05:13.944Z", 10);
    age_file(&old_path);
    write_single_claude_record(&home, "recent.jsonl", "2026-08-07T04:05:13.944Z", 20);

    read_offline(&home, full_time_input(true));
    let recent = read_offline(&home, august_input(true));
    assert_eq!(output_tokens(&recent), 20);
    assert_eq!(
        claude_scanned_files(&recent),
        1,
        "the aged file is outside August"
    );
    assert!(cached_record_count(&home, &old_path).is_some());
    reset_transcript_parse_count();

    let full_time = read_offline(&home, full_time_input(true));
    assert_eq!(output_tokens(&full_time), 30);
    assert_eq!(claude_scanned_files(&full_time), 2);
    assert_eq!(transcript_parse_count(), 0);

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn retained_history_deleted_historical_file_is_pruned() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-retained-history-delete");
    let old_path = write_single_claude_record(&home, "old.jsonl", "2025-01-07T04:05:13.944Z", 10);
    age_file(&old_path);
    write_single_claude_record(&home, "recent.jsonl", "2026-08-07T04:05:13.944Z", 20);

    read_offline(&home, full_time_input(true));
    std::fs::remove_file(&old_path).unwrap();
    read_offline(&home, august_input(true));
    assert!(cached_record_count(&home, &old_path).is_none());

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn retained_history_mixed_age_totals_equal_from_scratch_scan() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-retained-history-equality");
    let old_path = write_single_claude_record(&home, "old.jsonl", "2025-01-07T04:05:13.944Z", 10);
    age_file(&old_path);
    write_single_claude_record(&home, "recent.jsonl", "2026-08-07T04:05:13.944Z", 20);

    let warm = read_offline(&home, full_time_input(true));
    assert_eq!(output_tokens(&warm), 30);
    assert_eq!(record_count(&warm), 2);
    assert!(cached_record_count(&home, &old_path).is_some());
    for cache_name in [
        "usage-source-index.json",
        "usage-scan-cache.json",
        "usage-summary-cache.json",
    ] {
        let _ = std::fs::remove_file(home.join(".on-n-off").join(cache_name));
    }

    let from_scratch = read_offline(&home, full_time_input(true));
    assert_eq!(output_tokens(&from_scratch), 30);
    assert_eq!(record_count(&from_scratch), 2);
    assert_eq!(from_scratch.buckets, warm.buckets);

    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn scans_claude_fixture_and_dedupes() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-scan");
    write_claude_transcript(&home);
    let rates_doc = serde_json::json!({
        "claude-fable-5": {
            "input_cost_per_token": 1e-5,
            "output_cost_per_token": 5e-5,
            "cache_read_input_token_cost": 1e-6,
            "cache_creation_input_token_cost": 1.25e-5
        }
    });
    let summary = pricing::with_test_fetch(Some(rates_doc), || {
        read_summary_in(&home, august_input(false))
    })
    .unwrap();
    let claude = summary
        .sources
        .iter()
        .find(|s| s.provider == AgentId::Claude)
        .unwrap();
    assert_eq!(claude.status, UsageSourceStatus::Ok);
    assert_eq!(claude.scanned_files, 1);
    assert_eq!(summary.buckets.len(), 1);
    assert_eq!(summary.buckets[0].records, 1);
    assert_eq!(summary.buckets[0].totals.output_tokens, 20);
    assert_eq!(summary.buckets[0].cost_source, UsageCostSource::ModelPriced);
    let expected = 10.0 * 1e-5 + 20.0 * 5e-5;
    assert!((summary.buckets[0].cost_usd - expected).abs() < 1e-12);
    assert_eq!(summary.pricing.status, UsagePricingStatus::Fresh);
    assert!(summary.pricing.known_models >= 1);

    let again = read_offline(&home, august_input(true));
    assert_eq!(again.buckets[0].totals.output_tokens, 20);
    assert_eq!(again.pricing.status, UsagePricingStatus::Cached);
    assert!(!again.cache_hit);
    assert!(home
        .join(".on-n-off")
        .join("usage-scan-cache.json")
        .is_file());

    let cached = read_offline(&home, august_input(false));
    assert!(cached.cache_hit);
    assert_eq!(cached.scan_duration_ms, 0);
    assert_eq!(cached.buckets[0].totals.output_tokens, 20);

    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn tokens_still_returned_when_rates_unavailable() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-unpriced");
    write_claude_transcript(&home);
    let summary = read_offline(&home, august_input(false));
    assert_eq!(summary.pricing.status, UsagePricingStatus::Unavailable);
    assert_eq!(summary.buckets[0].cost_source, UsageCostSource::Unpriced);
    assert_eq!(summary.buckets[0].totals.output_tokens, 20);
    let _ = std::fs::remove_dir_all(&home);
}

fn refused_before_any_home(input: UsageSummaryInput) -> AdapterError {
    read_summary_from(input, || {
        panic!("an invalid window must be refused before a home is resolved")
    })
    .unwrap_err()
}

#[test]
fn invalid_window_errors() {
    let err = refused_before_any_home(day_input("2026-08-10", "2026-08-01", false));
    assert!(err.message.contains("after untilDay"), "{}", err.message);
}

#[test]
fn hourly_windows_need_exact_bounds_at_most_a_day_apart() {
    let refusals = [
        ("", "2026-08-07T01:00:00Z", "valid sinceTime and untilTime"),
        ("2026-08-07T00:00:00Z", "", "valid sinceTime and untilTime"),
        (
            "seven",
            "2026-08-07T01:00:00Z",
            "valid sinceTime and untilTime",
        ),
        (
            "2026-08-07T01:00:00Z",
            "2026-08-07T01:00:00Z",
            "at most 24 hours",
        ),
        (
            "2026-08-07T00:00:00Z",
            "2026-08-08T00:00:01Z",
            "at most 24 hours",
        ),
    ];
    for (since, until, reason) in refusals {
        let err = refused_before_any_home(hourly_input(since, until));
        assert!(
            err.message.contains(reason),
            "{since}..{until}: {}",
            err.message
        );
    }
}

#[test]
fn a_window_east_of_utc_reads_transcripts_written_before_its_utc_midnight() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-summary-east-of-utc");
    let path = write_single_claude_record(&home, "tokyo.jsonl", "2026-07-31T20:00:00.000Z", 20);
    set_mtime(&path, "2026-07-31T20:00:01Z");

    let summary = read_offline(
        &home,
        UsageSummaryInput {
            time_zone: "Asia/Tokyo".into(),
            ..august_input(false)
        },
    );

    assert_eq!(output_tokens(&summary), 20);
    let days: Vec<&str> = summary
        .buckets
        .iter()
        .map(|bucket| bucket.day.as_str())
        .collect();
    assert_eq!(days, ["2026-08-01"]);
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn an_hourly_window_of_exactly_a_day_is_read_into_hour_buckets() {
    let _serial = pricing::lock_rates_state();
    let home = scratch_dir("usage-hourly-day");
    write_claude_transcript(&home);

    let summary = read_offline(
        &home,
        hourly_input("2026-08-07T00:00:00Z", "2026-08-08T00:00:00Z"),
    );
    assert_eq!(output_tokens(&summary), 20);
    let hours: Vec<_> = summary
        .buckets
        .iter()
        .map(|bucket| bucket.hour_start.as_deref())
        .collect();
    assert_eq!(hours, [Some("2026-08-07T04:00:00.000Z")]);

    let _ = std::fs::remove_dir_all(home);
}

#[test]
#[ignore = "real-home performance probe; not part of CI"]
fn bench_real_home_usage_summary() {
    let home = crate::paths::probe_home();
    let until = jiff::ZonedDateTime::now().date();
    let mut output = Vec::new();
    let windows = [("7d", 7), ("30d", 30), ("90d", 90)];
    for (label, days) in windows {
        let since = until - jiff::Span::new().days(days - 1);
        let input = UsageSummaryInput {
            since_day: since.to_string(),
            until_day: until.to_string(),
            time_zone: "America/Sao_Paulo".into(),
            resolution: Some("day".into()),
            since_time: None,
            until_time: None,
            force: false,
        };
        output.push(format!(
            "bench window={label} {} .. {}",
            input.since_day, input.until_day
        ));
        let measurements = [("forced", true), ("cache-attempt", false)].map(|(pass, force)| {
            let wall = Instant::now();
            let dto = read_summary_in(
                &home,
                UsageSummaryInput {
                    force,
                    ..input.clone()
                },
            )
            .expect("read_summary");
            (pass, force, wall.elapsed().as_millis(), dto)
        });
        for (pass, force, wall_ms, dto) in measurements {
            let scanned: u64 = dto.sources.iter().map(|source| source.scanned_files).sum();
            let skipped: u64 = dto.sources.iter().map(|source| source.skipped_files).sum();
            let sessions: u64 = dto
                .sources
                .iter()
                .map(|source| source.distinct_sessions)
                .sum();
            output.push(format!(
                "window={label} pass={pass} wall_ms={wall_ms} scan_duration_ms={} cache_hit={} buckets={} scanned_files={} skipped_files={} sessions={sessions}",
                dto.scan_duration_ms,
                dto.cache_hit,
                dto.buckets.len(),
                scanned,
                skipped,
            ));
            if force {
                assert!(!dto.cache_hit);
            }
        }
    }

    let full_time = UsageSummaryInput {
        since_day: "2020-01-01".into(),
        until_day: until.to_string(),
        time_zone: "America/Sao_Paulo".into(),
        resolution: Some("day".into()),
        since_time: None,
        until_time: None,
        force: true,
    };
    let measurements = (1..=2)
        .map(|pass| {
            let wall = Instant::now();
            let dto = read_summary_in(&home, full_time.clone()).expect("read_summary");
            (pass, wall.elapsed().as_millis(), dto)
        })
        .collect::<Vec<_>>();
    for (pass, wall_ms, dto) in measurements {
        let scanned: u64 = dto.sources.iter().map(|source| source.scanned_files).sum();
        let skipped: u64 = dto.sources.iter().map(|source| source.skipped_files).sum();
        let sessions: u64 = dto
            .sources
            .iter()
            .map(|source| source.distinct_sessions)
            .sum();
        output.push(format!(
            "window=full pass={pass} wall_ms={wall_ms} scan_duration_ms={} cache_hit={} buckets={} scanned_files={} skipped_files={} sessions={sessions}",
            dto.scan_duration_ms,
            dto.cache_hit,
            dto.buckets.len(),
            scanned,
            skipped,
        ));
        assert!(!dto.cache_hit);
    }
    for line in output {
        eprintln!("{line}");
    }
}
