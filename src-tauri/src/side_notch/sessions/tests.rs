use super::*;
use crate::timestamp::TimestampExt;
use jiff::Timestamp;

fn claude_file(dir: &Path, pid: u32, body: serde_json::Value) {
    fs::write(dir.join(format!("{pid}.json")), body.to_string()).unwrap();
}

#[test]
fn claude_lists_live_interactive_sessions_newest_first() {
    let dir = crate::paths::scratch_dir("notch-claude-sessions");
    let now = Timestamp::now();
    let now_ms = now.epoch_millis();
    claude_file(
        &dir,
        100,
        serde_json::json!({
            "pid": 100, "sessionId": "aaaa-11", "name": "on-n-off-11", "entrypoint": "claude-desktop",
            "cwd": "/Users/me/Documents/on-n-off", "status": null,
            "updatedAt": null, "statusUpdatedAt": null
        }),
    );
    claude_file(
        &dir,
        200,
        serde_json::json!({
            "pid": 200, "sessionId": "bbbb-22", "name": "webapp-b4", "entrypoint": "cli",
            "cwd": "/Users/me/Documents/acme/webapp", "status": "busy",
            "updatedAt": now_ms - 300_000, "statusUpdatedAt": now_ms - 240_000
        }),
    );
    claude_file(
        &dir,
        300,
        serde_json::json!({
            "pid": 300, "sessionId": "cccc-33", "entrypoint": "sdk-ts",
            "cwd": "/Users/me/Documents/acme", "status": "idle", "updatedAt": now_ms - 60_000
        }),
    );
    fs::write(dir.join("broken.json"), "{not json").unwrap();
    fs::write(dir.join("300.key"), "secret").unwrap();

    let sessions = read_claude(&dir, now, |pids| {
        assert_eq!(pids.len(), 3);
        [200, 300].into_iter().collect()
    });

    assert_eq!(sessions.len(), 2, "dead pid 100 must be dropped");
    assert_eq!(sessions[0].name, "acme");
    assert_eq!(sessions[0].place, "SDK");
    assert_eq!(sessions[0].status, SessionStatus::Idle);
    assert_eq!(sessions[1].name, "webapp-b4");
    assert_eq!(sessions[1].place, "Terminal");
    assert_eq!(sessions[1].project, "webapp");
    assert_eq!(sessions[1].status, SessionStatus::Working);
    assert_eq!(
        sessions[1].last_active_at,
        rfc3339(now_ms - 240_000, now),
        "the newer of statusUpdatedAt / updatedAt"
    );
    let json = serde_json::to_value(&sessions[1]).unwrap();
    assert_eq!(json["status"], "working");
    assert_eq!(json["lastActiveAt"], sessions[1].last_active_at);
    assert!(json.get("cwd").is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn claude_desktop_sessions_without_status_fall_back_to_idle_and_file_time() {
    let dir = crate::paths::scratch_dir("notch-claude-desktop");
    let now = Timestamp::now();
    claude_file(
        &dir,
        18437,
        serde_json::json!({
            "pid": 18437, "sessionId": "dddd-28", "name": "on-n-off-28",
            "entrypoint": "claude-desktop", "cwd": "/Users/me/Documents/personal/on-n-off"
        }),
    );
    let sessions = read_claude(&dir, now, |pids| pids.iter().copied().collect());
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].place, "Desktop");
    assert_eq!(sessions[0].status, SessionStatus::Idle);
    assert_eq!(
        sessions[0].last_active_at,
        rfc3339(mtime_ms(&dir.join("18437.json")), now)
    );
    assert!(read_claude(&dir.join("missing"), now, |_| HashSet::new()).is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn claude_skips_oversize_session_files_without_reading_them() {
    let dir = crate::paths::scratch_dir("notch-claude-oversize");
    let padding = "x".repeat(CLAUDE_MAX_FILE_BYTES);
    claude_file(
        &dir,
        7,
        serde_json::json!({"pid": 7, "name": "big", "note": padding}),
    );
    claude_file(&dir, 8, serde_json::json!({"pid": 8, "name": "small"}));
    let sessions = read_claude(&dir, Timestamp::now(), |pids| {
        pids.iter().copied().collect()
    });
    assert_eq!(
        sessions.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["small"]
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn other_providers_have_no_sessions_and_ordering_caps_the_list() {
    let home = crate::paths::scratch_dir("notch-sessions-home");
    assert!(read(AgentId::Cursor, &home, Timestamp::now()).is_empty());
    assert!(read(AgentId::Antigravity, &home, Timestamp::now()).is_empty());
    let observed: Vec<Observed> = (0..20)
        .map(|index| Observed {
            session: LiveSession {
                id: index.to_string(),
                name: format!("s{index}"),
                place: "Terminal".into(),
                project: "p".into(),
                status: SessionStatus::Idle,
                last_active_at: String::new(),
            },
            last_active_ms: index,
        })
        .collect();
    let sessions = finish(observed);
    assert_eq!(sessions.len(), MAX_SESSIONS);
    assert_eq!(sessions[0].id, "19");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn antigravity_reads_presence_and_recent_user_sessions_skipping_subagents() {
    let home = crate::paths::scratch_dir("notch-antigravity-sessions");
    let cli_root = crate::paths::antigravity_cli_root_for(&home);
    let write_transcript = |id: &str, lines: &[serde_json::Value]| {
        let dir = cli_root
            .join("brain")
            .join(id)
            .join(".system_generated")
            .join("logs");
        fs::create_dir_all(&dir).unwrap();
        let body: String = lines.iter().map(|line| format!("{line}\n")).collect();
        fs::write(dir.join("transcript.jsonl"), body).unwrap();
    };
    write_transcript(
        "conv-live-aa",
        &[
            serde_json::json!({
                "type": "USER_INPUT",
                "cwd": "/Users/me/Documents/acme/webapp",
                "content": "hello"
            }),
            serde_json::json!({
                "type": "PLANNER_RESPONSE",
                "tool_calls": [{ "name": "read_file" }]
            }),
        ],
    );
    write_transcript(
        "conv-idle-bb",
        &[
            serde_json::json!({
                "type": "USER_INPUT",
                "content": "done"
            }),
            serde_json::json!({
                "type": "PLANNER_RESPONSE",
                "content": "all set"
            }),
        ],
    );
    write_transcript(
        "conv-subagent-cc",
        &[serde_json::json!({
            "type": "PLANNER_RESPONSE",
            "content": "background subagent"
        })],
    );
    fs::create_dir_all(cli_root.join("presence")).unwrap();
    fs::write(cli_root.join("presence").join("conv-live-aa.lock"), "").unwrap();

    let sessions = read(AgentId::Antigravity, &home, Timestamp::now());
    assert_eq!(sessions.len(), 2, "{sessions:?}");
    let live = sessions
        .iter()
        .find(|session| session.id == "conv-live-aa")
        .unwrap();
    assert_eq!(live.status, SessionStatus::Working);
    assert_eq!(live.project, "webapp");
    assert_eq!(live.name, "webapp-aa");
    assert_eq!(live.place, "Terminal");
    let idle = sessions
        .iter()
        .find(|session| session.id == "conv-idle-bb")
        .unwrap();
    assert_eq!(idle.status, SessionStatus::Idle);
    assert_eq!(idle.project, "Antigravity");
    assert_eq!(idle.name, "Antigravity-bb");
    assert!(sessions
        .iter()
        .all(|session| session.id != "conv-subagent-cc"));
    fs::remove_dir_all(home).unwrap();
}
