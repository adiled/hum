use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};
use thrum_core::{Bloom, Petal, PetalKind};
use uuid::Uuid;

use crate::reach::ToolResult;
use crate::stream::{CONTINUE, said};
use crate::transcript::{answer_of, entry_type, iso_now, last_uuid, parts_of};

pub const GRAFTED_MODEL: &str = "claude-sonnet-4-5-20250929";
pub const GRAFTED_VERSION: &str = "2.1.86";
pub const OWN_TOOLS: &[&str] = &[
    "Agent", "Task", "TaskCreate", "TaskGet", "TaskList", "TaskUpdate", "TaskOutput", "TaskStop", "TodoWrite", "WebSearch", "WebFetch",
];

pub fn tool_name_for_claude(name: &str) -> String {
    if OWN_TOOLS.contains(&name) { name.to_owned() } else { format!("mcp__{}__{name}", crate::reach::SERVER) }
}

fn turn(role: &str, content: Vec<Value>) -> Value {
    json!({ "role": role, "content": content })
}

fn role_of(turn: &Value) -> &str {
    turn.get("role").and_then(Value::as_str).unwrap_or_default()
}

fn content_of(turn: &Value) -> &[Value] {
    turn.get("content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn kind_of(part: &Value) -> &str {
    part.get("type").and_then(Value::as_str).unwrap_or_default()
}

pub fn opens(role: &str, content: &[Value]) -> bool {
    role == "user"
        && content.iter().any(|part| kind_of(part) == "text")
        && !content.iter().any(|part| kind_of(part) == "tool_result" || part.get("text").and_then(Value::as_str) == Some(CONTINUE))
}

fn turn_opens(turn: &Value) -> bool {
    opens(role_of(turn), content_of(turn))
}

fn entry_opens(entry: &Value) -> bool {
    opens(entry_type(entry), parts_of(entry))
}

fn completed_turns(said: impl Iterator<Item = (bool, bool)>) -> usize {
    let mut completed = 0;
    let mut opened = false;
    for (opens, replies) in said {
        if opens {
            opened = true;
        } else if replies && opened {
            completed += 1;
            opened = false;
        }
    }
    completed
}

fn grown_part(petal: &Petal) -> Option<Value> {
    match petal.kind.as_str() {
        "text" => petal.text.as_ref().filter(|text| !text.is_empty()).map(|text| json!({ "type": "text", "text": text })),
        "sepal" => petal.propolis.as_ref().filter(|seal| !seal.is_empty()).map(|seal| {
            json!({ "type": "thinking", "thinking": petal.text.clone().unwrap_or_default(), "signature": seal })
        }),
        "tendril" => Some(json!({
            "type": "tool_use",
            "id": petal.call_id.clone().unwrap_or_default(),
            "name": tool_name_for_claude(petal.name.as_deref().unwrap_or_default()),
            "input": petal.args.clone().unwrap_or_else(|| json!({})),
        })),
        _ => None,
    }
}

fn answer_to_claude(petal: &Petal) -> Value {
    let grasped = ToolResult::of(&json!({ "result": petal.result, "isError": petal.is_error }));
    let mut answer = json!({ "type": "tool_result", "tool_use_id": petal.call_id.clone().unwrap_or_default(), "content": grasped.said_to_claude() });
    if grasped.is_error {
        answer["is_error"] = Value::Bool(true);
    }
    answer
}

pub fn ends_in_grasps(blooms: &[Bloom]) -> bool {
    blooms
        .last()
        .and_then(|b| b.grew.as_ref())
        .and_then(|grew| grew.iter().rev().find(|p| p.kind != PetalKind::Sepal.as_str()))
        .is_some_and(|p| p.kind == PetalKind::Grasp.as_str())
}

pub fn prior_of(blooms: &[Bloom]) -> Vec<Value> {
    let mut prior = Vec::new();
    for bloom in blooms {
        let words: Vec<Value> = said(bloom.content.as_deref().unwrap_or_default())
            .into_iter()
            .filter(|part| part.get("text").and_then(Value::as_str) != Some(""))
            .collect();
        if !words.is_empty() {
            prior.push(turn("user", words));
        }
        let mut grew = Vec::new();
        let mut answers = Vec::new();
        for petal in bloom.grew.iter().flatten() {
            if petal.kind == PetalKind::Grasp.as_str() {
                if !grew.is_empty() {
                    prior.push(turn("assistant", std::mem::take(&mut grew)));
                }
                answers.push(answer_to_claude(petal));
                continue;
            }
            if !answers.is_empty() {
                prior.push(turn("user", std::mem::take(&mut answers)));
            }
            grew.extend(grown_part(petal));
        }
        if !grew.is_empty() {
            prior.push(turn("assistant", grew));
        }
        if !answers.is_empty() {
            prior.push(turn("user", answers));
        }
    }
    prior
}

pub fn tell(prior: &mut [Value], instructions: &str) -> bool {
    let Some(first) = prior.iter_mut().find(|t| turn_opens(t)) else { return false };
    let Some(content) = first.get_mut("content").and_then(Value::as_array_mut) else { return false };
    content.insert(0, json!({ "type": "text", "text": instructions }));
    true
}

fn late_answers(history: &[Value], held: &[Value]) -> Vec<Value> {
    let last_turn = &history[history.iter().rposition(turn_opens).map_or(0, |i| i + 1)..];
    let held_turn = &held[held.iter().rposition(entry_opens).map_or(0, |i| i + 1)..];
    let held_parts = || held_turn.iter().flat_map(parts_of);
    let named: HashMap<&str, &str> = held_parts()
        .filter(|p| kind_of(p) == "tool_use")
        .filter_map(|p| Some((p.get("id")?.as_str()?, p.get("name")?.as_str()?)))
        .collect();
    let mut held_answers: Vec<(&str, &str, String)> = held_parts()
        .filter(|p| kind_of(p) == "tool_result")
        .filter_map(|p| {
            let id = p.get("tool_use_id")?.as_str()?;
            Some((id, *named.get(id)?, answer_of(p.get("content"))))
        })
        .collect();
    let used: HashSet<&str> = held.iter().flat_map(parts_of).filter(|p| kind_of(p) == "tool_use").filter_map(|p| p.get("id")?.as_str()).collect();
    let calls: Vec<&Value> = last_turn.iter().filter(|t| role_of(t) == "assistant").flat_map(content_of).filter(|p| kind_of(p) == "tool_use").collect();
    let mut late: Vec<(Value, Value)> = Vec::new();
    for answer in last_turn.iter().filter(|t| role_of(t) == "user").flat_map(content_of).filter(|p| kind_of(p) == "tool_result") {
        let id = answer.get("tool_use_id").and_then(Value::as_str);
        let Some(call) = calls.iter().find(|c| id.is_some() && c.get("id").and_then(Value::as_str) == id) else { continue };
        let name = call.get("name").and_then(Value::as_str).unwrap_or_default();
        let words = answer_of(answer.get("content"));
        let same_call = held_answers.iter().position(|(i, _, a)| Some(*i) == id && *a == words);
        match same_call.or_else(|| held_answers.iter().position(|(_, n, a)| *n == name && *a == words)) {
            Some(i) => {
                held_answers.swap_remove(i);
            }
            None => late.push(((*call).clone(), answer.clone())),
        }
    }
    if late.is_empty() {
        return Vec::new();
    }
    for (call, answer) in late.iter_mut() {
        if call.get("id").and_then(Value::as_str).is_some_and(|id| used.contains(id)) {
            let fresh = format!("toolu_hum_{}", Uuid::new_v4().simple());
            call["id"] = json!(fresh);
            answer["tool_use_id"] = json!(fresh);
        }
    }
    let (calls, answers): (Vec<Value>, Vec<Value>) = late.into_iter().unzip();
    vec![turn("assistant", calls), turn("user", answers)]
}

pub fn graft(prior: &[Value], path: &Path, session_id: &str, cwd: &Path) -> Result<usize> {
    let history = match prior.last() {
        Some(last) if turn_opens(last) => &prior[..prior.len() - 1],
        _ => prior,
    };
    let held = crate::transcript::read_entries(path);
    let held_turns = completed_turns(held.iter().map(|e| (entry_opens(e), entry_type(e) == "assistant")));
    let grafted_turns = completed_turns(history.iter().map(|t| (turn_opens(t), role_of(t) == "assistant")));
    if held_turns > grafted_turns {
        return Ok(0);
    }
    if held_turns == grafted_turns {
        return stitch(path, session_id, &late_answers(history, &held), cwd);
    }
    let unheld = history.iter().enumerate().filter(|(_, t)| turn_opens(t)).nth(held_turns).map_or(history.len(), |(i, _)| i);
    stitch(path, session_id, &history[unheld..], cwd)
}

fn entry_of(turn: &Value, uuid: &str, parent: Option<&str>, session_id: &str, cwd: &str) -> Value {
    let content = content_of(turn);
    let mut entry = json!({
        "uuid": uuid,
        "parentUuid": parent,
        "sessionId": session_id,
        "isSidechain": false,
        "timestamp": iso_now(),
        "userType": "external",
        "entrypoint": "sdk-cli",
        "version": GRAFTED_VERSION,
        "gitBranch": "main",
        "cwd": cwd,
    });
    let said = if role_of(turn) == "assistant" {
        let id = uuid.replace('-', "");
        json!({
            "type": "assistant",
            "requestId": format!("req_01{id}"),
            "message": {
                "model": GRAFTED_MODEL,
                "id": format!("msg_01{id}"),
                "type": "message",
                "role": "assistant",
                "content": content,
                "stop_reason": "end_turn",
                "stop_sequence": Value::Null,
                "usage": { "input_tokens": 0, "output_tokens": 0, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0 },
            },
        })
    } else {
        json!({
            "type": "user",
            "promptId": Uuid::new_v4().to_string(),
            "permissionMode": "default",
            "message": { "role": "user", "content": content },
        })
    };
    if let (Some(entry), Value::Object(said)) = (entry.as_object_mut(), said) {
        entry.extend(said);
    }
    entry
}

fn stitch(path: &Path, session_id: &str, turns: &[Value], cwd: &Path) -> Result<usize> {
    if !turns.iter().any(|t| role_of(t) == "assistant") {
        return Ok(0);
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path).with_context(|| format!("open {}", path.display()))?;
    let cwd = cwd.to_string_lossy();
    let mut parent = last_uuid(path);
    let mut replies = 0;
    for turn in turns.iter().filter(|t| !content_of(t).is_empty()) {
        let uuid = Uuid::new_v4().to_string();
        writeln!(file, "{}", entry_of(turn, &uuid, parent.as_deref(), session_id, &cwd))?;
        replies += usize::from(role_of(turn) == "assistant");
        parent = Some(uuid);
    }
    Ok(replies)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_opens_with_words_and_not_with_answers_or_the_continue_line() {
        assert!(opens("user", &[json!({ "type": "text", "text": "hi" })]));
        assert!(!opens("assistant", &[json!({ "type": "text", "text": "hi" })]));
        assert!(!opens("user", &[json!({ "type": "tool_result", "tool_use_id": "t" }), json!({ "type": "text", "text": "note" })]));
        assert!(!opens("user", &[json!({ "type": "text", "text": CONTINUE })]));
    }

    #[test]
    fn a_turn_is_completed_by_a_reply_to_its_words() {
        let said = [(true, false), (false, true), (false, false), (false, true), (true, false)];
        assert_eq!(completed_turns(said.into_iter()), 1, "answers and replies after the first reply are the same turn");
    }

    #[test]
    fn claudes_own_tools_keep_their_names_and_the_blooms_are_the_hums() {
        assert_eq!(tool_name_for_claude("Agent"), "Agent");
        assert_eq!(tool_name_for_claude("bash"), "mcp__hum__bash");
    }
}
