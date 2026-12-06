use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

pub const SYNTHETIC_MODEL: &str = "<synthetic>";

pub fn projects_dir() -> PathBuf {
    hum_paths::home().join(".claude").join("projects")
}

pub fn project_dir_name(cwd: &Path) -> String {
    let dashed: String = cwd.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    dashed.trim_end_matches('-').to_owned()
}

pub fn session_path(cwd: &Path, session_id: &str) -> PathBuf {
    projects_dir().join(project_dir_name(cwd)).join(format!("{session_id}.jsonl"))
}

pub fn find_session(session_id: &str) -> Option<PathBuf> {
    let file = format!("{session_id}.jsonl");
    fs::read_dir(projects_dir()).ok()?.flatten().map(|project| project.path().join(&file)).find(|path| path.is_file())
}

pub fn begin(cwd: &Path, session_id: &str) -> Result<PathBuf> {
    let path = session_path(cwd, session_id);
    let dir = path.parent().context("a transcript lives in a project folder")?;
    fs::create_dir_all(dir).with_context(|| format!("mkdir {}", dir.display()))?;
    let summary = json!({
        "type": "summary",
        "summary": "hum session",
        "leafUuid": Value::Null,
        "sessionId": session_id,
        "timestamp": iso_now(),
    });
    fs::write(&path, format!("{summary}\n")).with_context(|| format!("write {}", path.display()))?;
    Ok(path)
}

pub fn iso_now() -> String {
    humantime::format_rfc3339_millis(std::time::SystemTime::now()).to_string()
}

fn with_parts(mut entry: Value) -> Value {
    if let Some(words) = entry.pointer("/message/content").and_then(Value::as_str).map(str::to_owned) {
        entry["message"]["content"] = json!([{ "type": "text", "text": words }]);
    }
    entry
}

pub fn read_entries(path: &Path) -> Vec<Value> {
    let Ok(raw) = fs::read_to_string(path) else { return Vec::new() };
    raw.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()).map(with_parts).collect()
}

pub fn entry_type(entry: &Value) -> &str {
    entry.get("type").and_then(Value::as_str).unwrap_or_default()
}

pub fn parts_of(entry: &Value) -> &[Value] {
    entry.pointer("/message/content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

pub fn last_uuid(path: &Path) -> Option<String> {
    read_entries(path).iter().rev().find_map(|entry| entry.get("uuid").and_then(Value::as_str).map(str::to_owned))
}

pub fn last_model(path: &Path) -> Option<String> {
    read_entries(path)
        .iter()
        .rev()
        .filter(|entry| entry_type(entry) == "assistant")
        .filter_map(|entry| entry.pointer("/message/model").and_then(Value::as_str))
        .find(|model| *model != SYNTHETIC_MODEL && *model != crate::graft::GRAFTED_MODEL)
        .map(str::to_owned)
}

pub fn answer_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(words)) => words.clone(),
        Some(Value::Array(parts)) => parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

pub fn told(path: &Path) -> Option<String> {
    read_entries(path)
        .iter()
        .rev()
        .filter(|entry| entry_type(entry) == "user")
        .flat_map(|entry| parts_of(entry).iter().rev())
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .find_map(crate::instructed)
        .map(str::to_owned)
}

pub fn bytes_since_last_compaction(path: &Path) -> u64 {
    let Ok(raw) = fs::read_to_string(path) else { return 0 };
    let lines: Vec<&str> = raw.lines().collect();
    let boundary = lines.iter().rposition(|line| line.contains("\"compact_boundary\"")).unwrap_or(0);
    lines[boundary..].iter().map(|line| line.len() as u64 + 1).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_folder_is_its_cwd_dashed() {
        assert_eq!(project_dir_name(Path::new("/root/hum")), "-root-hum");
        assert_eq!(project_dir_name(Path::new("/a_b.c/d")), "-a-b-c-d");
        assert_eq!(project_dir_name(Path::new("/a//b/")), "-a--b", "runs stay, the trailing dash goes");
    }

    #[test]
    fn an_entry_of_bare_words_reads_as_one_text_part() {
        let entry = with_parts(json!({ "type": "user", "message": { "content": "hi" } }));
        assert_eq!(parts_of(&entry), [json!({ "type": "text", "text": "hi" })]);
        assert!(parts_of(&json!({ "type": "summary" })).is_empty());
    }

    #[test]
    fn an_answer_is_its_words_joined() {
        assert_eq!(answer_of(Some(&json!("a"))), "a");
        assert_eq!(answer_of(Some(&json!([{ "type": "text", "text": "a" }, { "type": "image" }, { "type": "text", "text": "b" }]))), "ab");
        assert_eq!(answer_of(None), "");
    }
}
