use super::{finish, mtime_ms, project_name, rfc3339, LiveSession, Observed, SessionStatus};
use crate::timestamp::TimestampExt;
use jiff::Timestamp;
use serde_json::Value;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const MAX_SESSIONS_SCAN: usize = 48;
const HEAD_BYTES: u64 = 64 * 1024;
const TAIL_BYTES: u64 = 128 * 1024;
const RECENT_MINUTES: i64 = 60;
const WORKING_MINUTES: i64 = 15;
const ACTIVE_WRITE_MINUTES: i64 = 2;

struct Candidate {
    id: String,
    transcript: PathBuf,
    written_ms: i64,
    active_ms: i64,
    present: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    Open,
    Closed,
    Unmarked,
}

impl Turn {
    fn status(self, age_ms: i64) -> SessionStatus {
        match self {
            Self::Open if age_ms <= WORKING_MINUTES * 60_000 => SessionStatus::Working,
            Self::Unmarked if age_ms <= ACTIVE_WRITE_MINUTES * 60_000 => SessionStatus::Working,
            Self::Open | Self::Closed | Self::Unmarked => SessionStatus::Idle,
        }
    }
}

pub(super) fn read(cli_root: &Path, now: Timestamp) -> Vec<LiveSession> {
    let presence = presence_locks(&cli_root.join("presence"));
    let brain = cli_root.join("brain");
    let Ok(entries) = fs::read_dir(&brain) else {
        return Vec::new();
    };
    let now_ms = now.epoch_millis();
    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(id) = dir
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.starts_with('.'))
            .map(str::to_string)
        else {
            continue;
        };
        let transcript = dir
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        if !transcript.is_file() {
            continue;
        }
        let written_ms = mtime_ms(&transcript);
        let lock_ms = presence.get(&id).copied();
        let present = lock_ms.is_some();
        let active_ms = lock_ms.map_or(written_ms, |ms| ms.max(written_ms));
        if present || now_ms - written_ms <= RECENT_MINUTES * 60_000 {
            candidates.push(Candidate {
                id,
                transcript,
                written_ms,
                active_ms,
                present,
            });
        }
    }
    candidates.sort_by_key(|candidate| Reverse(candidate.active_ms));
    candidates.truncate(MAX_SESSIONS_SCAN);

    let mut observed = Vec::new();
    let mut seen = HashSet::new();
    for candidate in candidates {
        if !seen.insert(candidate.id.clone()) {
            continue;
        }
        let head = read_head(&candidate.transcript);
        if !candidate.present && !head.has_user_input {
            continue;
        }
        let project = head
            .workspace
            .as_deref()
            .map(|cwd| project_name(Some(cwd)))
            .unwrap_or_else(|| "Antigravity".to_string());
        let name = suffixed(&project, &candidate.id);
        let status = tail_turn(&candidate.transcript).status(now_ms - candidate.written_ms);
        observed.push(Observed {
            session: LiveSession {
                id: candidate.id,
                name,
                place: "Terminal".into(),
                project,
                status,
                last_active_at: rfc3339(candidate.active_ms, now),
            },
            last_active_ms: candidate.active_ms,
        });
    }
    finish(observed)
}

fn presence_locks(dir: &Path) -> HashMap<String, i64> {
    let mut out = HashMap::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "lock") {
            continue;
        }
        let Some(id) = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|id| !id.trim().is_empty())
        else {
            continue;
        };
        out.insert(id.to_string(), mtime_ms(&path));
    }
    out
}

struct HeadInfo {
    has_user_input: bool,
    workspace: Option<String>,
}

fn read_head(transcript: &Path) -> HeadInfo {
    let Ok(file) = fs::File::open(transcript) else {
        return HeadInfo {
            has_user_input: false,
            workspace: None,
        };
    };
    let mut reader = BufReader::new(file).take(HEAD_BYTES);
    let mut buf = String::new();
    let mut has_user_input = false;
    let mut workspace = None;
    loop {
        buf.clear();
        let Ok(read) = reader.read_line(&mut buf) else {
            break;
        };
        if read == 0 {
            break;
        }
        let Ok(value) = serde_json::from_str::<Value>(&buf) else {
            continue;
        };
        if value.get("type").and_then(Value::as_str) == Some("USER_INPUT") {
            has_user_input = true;
        }
        if workspace.is_none() {
            workspace = value
                .get("cwd")
                .or_else(|| value.get("workspace"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(str::to_string);
        }
        if has_user_input && workspace.is_some() {
            break;
        }
    }
    HeadInfo {
        has_user_input,
        workspace,
    }
}

fn tail_turn(transcript: &Path) -> Turn {
    let Ok(mut file) = fs::File::open(transcript) else {
        return Turn::Unmarked;
    };
    let Ok(meta) = file.metadata() else {
        return Turn::Unmarked;
    };
    if file
        .seek(SeekFrom::Start(meta.len().saturating_sub(TAIL_BYTES)))
        .is_err()
    {
        return Turn::Unmarked;
    }
    let mut tail = Vec::new();
    if file.read_to_end(&mut tail).is_err() {
        return Turn::Unmarked;
    }
    let mut turn = Turn::Unmarked;
    for line in tail.split(|byte| *byte == b'\n') {
        let Ok(text) = std::str::from_utf8(line) else {
            continue;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        match value.get("type").and_then(Value::as_str) {
            Some("USER_INPUT") | Some("GENERIC") => turn = Turn::Open,
            Some("PLANNER_RESPONSE") => {
                let calling_tools = value
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .is_some_and(|calls| !calls.is_empty());
                turn = if calling_tools {
                    Turn::Open
                } else {
                    Turn::Closed
                };
            }
            _ => {}
        }
    }
    turn
}

fn suffixed(project: &str, id: &str) -> String {
    let start = id.char_indices().rev().nth(1).map_or(0, |(index, _)| index);
    let suffix = &id[start..];
    if suffix.is_empty() {
        project.to_string()
    } else {
        format!("{project}-{suffix}")
    }
}
