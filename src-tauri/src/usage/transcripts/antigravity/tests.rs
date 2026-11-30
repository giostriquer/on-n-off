use super::*;
use crate::paths::scratch_dir;
use crate::usage::transcripts::{inventory_transcript_files_for, read_transcript};
use std::fs;

#[test]
fn parses_planner_responses_and_tracks_model_selection() {
    let root = scratch_dir("agy-usage-transcript");
    let logs = root
        .join(".gemini")
        .join("antigravity-cli")
        .join("brain")
        .join("conv-1234")
        .join(".system_generated")
        .join("logs");
    fs::create_dir_all(&logs).unwrap();
    let transcript = logs.join("transcript.jsonl");
    let full = logs.join("transcript_full.jsonl");
    let body = concat!(
        r#"{"step_index":0,"type":"USER_INPUT","created_at":"2026-11-29T20:18:03Z","content":"<USER_SETTINGS_CHANGE>\nThe user changed setting `Model Selection` from None to Gemini 4 Neon (XHigh). No need to comment.\n</USER_SETTINGS_CHANGE>"}"#,
        "\n",
        r#"{"step_index":1,"type":"PLANNER_RESPONSE","created_at":"2026-11-29T20:18:05Z","input_tokens":8145,"cache_read_tokens":0,"output_tokens":35}"#,
        "\n",
        r#"{"step_index":2,"type":"GENERIC","created_at":"2026-11-29T20:18:06Z","content":"tool output"}"#,
        "\n",
        r#"{"step_index":3,"type":"PLANNER_RESPONSE","created_at":"2026-11-29T20:18:10Z","input_tokens":4432,"cache_read_tokens":8453,"output_tokens":1321}"#,
        "\n",
    );
    fs::write(&transcript, body).unwrap();
    fs::write(&full, body).unwrap();

    let inventory = inventory_transcript_files_for(
        UsageProvider::Antigravity,
        Antigravity.dirs(&root).reported(),
        i64::MIN,
    );
    assert_eq!(inventory.files.len(), 1);
    assert_eq!(
        inventory.files[0].path.file_name().and_then(|n| n.to_str()),
        Some("transcript.jsonl")
    );

    let records = read_transcript(&transcript, UsageProvider::Antigravity).expect("records");
    assert_eq!(records.len(), 2);

    assert_eq!(records[0].provider, UsageProvider::Antigravity);
    assert_eq!(records[0].session_id, "conv-1234");
    assert_eq!(records[0].model, "gemini-4-neon");
    assert_eq!(records[0].totals.uncached_input_tokens, 8145);
    assert_eq!(records[0].totals.cached_input_tokens, 0);
    assert_eq!(records[0].totals.output_tokens, 35);
    assert_eq!(records[0].copy_key.as_deref(), Some("conv-1234:1"));

    assert_eq!(records[1].model, "gemini-4-neon");
    assert_eq!(records[1].totals.uncached_input_tokens, 4432);
    assert_eq!(records[1].totals.cached_input_tokens, 8453);
    assert_eq!(records[1].totals.output_tokens, 1321);
    assert_eq!(records[1].copy_key.as_deref(), Some("conv-1234:3"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn subagent_transcript_without_model_selection_uses_default_model() {
    let root = scratch_dir("agy-usage-subagent");
    let logs = root
        .join(".gemini")
        .join("antigravity-cli")
        .join("brain")
        .join("sub-5678")
        .join(".system_generated")
        .join("logs");
    fs::create_dir_all(&logs).unwrap();
    let transcript = logs.join("transcript.jsonl");
    fs::write(
        &transcript,
        r#"{"step_index":1,"type":"PLANNER_RESPONSE","created_at":"2026-11-29T20:22:00Z","input_tokens":500,"cache_read_tokens":200,"output_tokens":100}"#,
    )
    .unwrap();

    let records = read_transcript(&transcript, UsageProvider::Antigravity).expect("records");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].session_id, "sub-5678");
    assert_eq!(records[0].model, DEFAULT_MODEL);
    assert_eq!(records[0].totals.uncached_input_tokens, 500);
    assert_eq!(records[0].totals.cached_input_tokens, 200);
    assert_eq!(records[0].totals.output_tokens, 100);

    let _ = fs::remove_dir_all(&root);
}
