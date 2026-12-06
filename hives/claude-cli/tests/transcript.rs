use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use claude_cli::transcript::{begin, bytes_since_last_compaction, find_session, last_model, last_uuid, read_entries, session_path};
use serde_json::json;
use tempfile::TempDir;

fn home_in_tempdir() -> (TempDir, MutexGuard<'static, ()>) {
    static HOME_HELD: OnceLock<Mutex<()>> = OnceLock::new();
    let guard = HOME_HELD.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    unsafe { std::env::set_var("HOME", dir.path()) };
    (dir, guard)
}

fn fixture_copied_into(home: &TempDir, name: &str) -> PathBuf {
    let copy = home.path().join(name);
    fs::copy(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name), &copy).expect("copy fixture");
    copy
}

#[test]
fn a_session_lives_under_claude_projects_in_its_dashed_cwd() {
    let (home, _held) = home_in_tempdir();
    let expected = home.path().join(".claude/projects/-tmp-proj/ses_abc123.jsonl");
    assert_eq!(session_path(Path::new("/tmp/proj"), "ses_abc123"), expected);
}

#[test]
fn a_begun_session_holds_one_summary() {
    let (_home, _held) = home_in_tempdir();
    let path = begin(Path::new("/tmp/proj"), "ses_seed").expect("begin");
    let entries = read_entries(&path);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["type"], "summary");
    assert_eq!(entries[0]["sessionId"], "ses_seed");
    assert!(entries[0]["leafUuid"].is_null());
}

#[test]
fn a_session_is_found_by_its_id_in_whichever_project_holds_it() {
    let (_home, _held) = home_in_tempdir();
    assert_eq!(find_session("ses_far"), None);
    let path = begin(Path::new("/elsewhere/project"), "ses_far").unwrap();
    assert_eq!(find_session("ses_far"), Some(path));
}

#[test]
fn the_last_uuid_is_the_last_entry_s() {
    let (home, _held) = home_in_tempdir();
    assert_eq!(last_uuid(&fixture_copied_into(&home, "two_turns.jsonl")).as_deref(), Some("11111111-2222-3333-4444-000000000004"));
    assert_eq!(last_uuid(&fixture_copied_into(&home, "empty.jsonl")), None, "a summary has no uuid");
    assert_eq!(last_uuid(&home.path().join("nope.jsonl")), None);
}

#[test]
fn the_last_model_is_the_last_real_reply_s() {
    let (home, _held) = home_in_tempdir();
    let path = home.path().join("models.jsonl");
    let lines = [
        json!({ "type": "assistant", "message": { "model": "claude-haiku-4-5" } }),
        json!({ "type": "assistant", "message": { "model": claude_cli::graft::GRAFTED_MODEL } }),
        json!({ "type": "assistant", "message": { "model": claude_cli::transcript::SYNTHETIC_MODEL } }),
    ];
    fs::write(&path, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    assert_eq!(last_model(&path).as_deref(), Some("claude-haiku-4-5"));
}

#[test]
fn what_claude_carries_after_a_compaction_is_what_follows_its_boundary() {
    let (home, _held) = home_in_tempdir();
    let path = home.path().join("compacted.jsonl");
    let early = format!("{}\n", json!({ "type": "user", "message": { "content": "x".repeat(100) } }));
    let boundary = format!("{}\n", json!({ "type": "system", "subtype": "compact_boundary" }));
    let late = format!("{}\n", json!({ "type": "user", "message": { "content": "y" } }));
    fs::write(&path, format!("{early}{late}")).unwrap();
    assert_eq!(bytes_since_last_compaction(&path), (early.len() + late.len()) as u64);
    fs::write(&path, format!("{early}{boundary}{late}")).unwrap();
    assert_eq!(bytes_since_last_compaction(&path), (boundary.len() + late.len()) as u64);
}
