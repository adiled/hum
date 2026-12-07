use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use claude_cli::graft::{Transcript, ends_in_grasps, graft, prior_of, tell};
use claude_cli::transcript::{begin, read_entries, session_path, told};
use serde_json::{Value, json};
use thrum_core::{Bloom, Petal};

fn home_in_tempdir() -> (tempfile::TempDir, MutexGuard<'static, ()>) {
    static HOME_HELD: OnceLock<Mutex<()>> = OnceLock::new();
    let guard = HOME_HELD.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    unsafe { std::env::set_var("HOME", dir.path()) };
    (dir, guard)
}

fn begun(home: &tempfile::TempDir, session: &str) -> (PathBuf, PathBuf) {
    let cwd = home.path().join("nest");
    std::fs::create_dir_all(&cwd).unwrap();
    begin(&cwd, session).unwrap();
    let path = session_path(&cwd, session);
    (cwd, path)
}

const CELL_MODEL: &str = "claude-haiku-4-5";

fn into<'a>(path: &'a Path, session_id: &'a str, cwd: &'a Path) -> Transcript<'a> {
    Transcript { path, session_id, cwd, model: CELL_MODEL }
}

fn petal(v: Value) -> Petal {
    serde_json::from_value(v).unwrap()
}

fn blooms() -> Vec<Bloom> {
    vec![
        Bloom {
            content: Some(vec![petal(json!({"kind": "text", "text": "what is here?"}))]),
            grew: Some(vec![
                petal(json!({"kind": "tendril", "callId": "c-1", "name": "bash", "args": {"command": "ls"}})),
                petal(json!({"kind": "grasp", "callId": "c-1", "result": "a.txt"})),
                petal(json!({"kind": "text", "text": "There is a.txt."})),
            ]),
        },
        Bloom {
            content: Some(vec![petal(json!({"kind": "text", "text": "and else?"}))]),
            grew: Some(vec![petal(json!({"kind": "text", "text": "Nothing else."}))]),
        },
    ]
}

fn delivered(mut b: Vec<Bloom>) -> Vec<Bloom> {
    let last = b.last_mut().unwrap().grew.get_or_insert_with(Vec::new);
    last.push(petal(json!({"kind": "tendril", "callId": "check_17", "name": "zsh_check", "args": {"id": 17}})));
    last.push(petal(json!({"kind": "grasp", "callId": "check_17", "result": "job 17 finished (exit 0)"})));
    b
}

fn held_with(extra: Vec<Value>) -> Vec<Bloom> {
    let mut b = blooms();
    b.last_mut().unwrap().grew.as_mut().unwrap().extend(extra.into_iter().map(petal));
    b
}

fn words(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

#[test]
fn a_graft_reads_as_the_turns_the_cell_would_have_taken() {
    let prior = prior_of(&blooms());
    let roles: Vec<&str> = prior.iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["user", "assistant", "user", "assistant", "user", "assistant"]);
    assert_eq!(prior[1]["content"][0], json!({ "type": "tool_use", "id": "c-1", "name": "mcp__hum__bash", "input": { "command": "ls" } }));
    assert_eq!(prior[2]["content"][0], json!({ "type": "tool_result", "tool_use_id": "c-1", "content": words("a.txt") }));
}

#[test]
fn a_graft_keeps_its_images_its_results_shapes_and_claudes_own_tools() {
    let image = json!({"kind": "pollen", "grain": {"kind": "image", "mediaType": "image/png", "data": "AAAA"}});
    let prior = prior_of(&[Bloom {
        content: Some(vec![petal(json!({"kind": "text", "text": "look"})), petal(image.clone())]),
        grew: Some(vec![
            petal(json!({"kind": "tendril", "callId": "t-1", "name": "Agent", "args": {"prompt": "go"}})),
            petal(json!({"kind": "grasp", "callId": "t-1", "result": [{"kind": "text", "text": "seen"}, image], "isError": true})),
        ]),
    }]);
    assert_eq!(prior[0]["content"][1]["source"], json!({ "type": "base64", "media_type": "image/png", "data": "AAAA" }));
    assert_eq!(prior[1]["content"][0]["name"], "Agent", "claude's own tool keeps its name");
    let answer = &prior[2]["content"][0];
    assert_eq!(answer["is_error"], true);
    assert_eq!(answer["content"][1]["type"], "image");
}

#[test]
fn a_sealed_thought_carries_into_the_graft_and_an_unsealed_one_does_not() {
    let prior = prior_of(&[Bloom {
        content: Some(vec![petal(json!({"kind": "text", "text": "think"}))]),
        grew: Some(vec![
            petal(json!({"kind": "sepal", "text": "hm", "propolis": "sig"})),
            petal(json!({"kind": "sepal", "text": "unsealed"})),
            petal(json!({"kind": "text", "text": "done"})),
        ]),
    }]);
    assert_eq!(prior[1]["content"], json!([
        { "type": "thinking", "thinking": "hm", "signature": "sig" },
        { "type": "text", "text": "done" },
    ]));
}

#[test]
fn a_system_prompt_is_told_in_the_first_turn_of_words() {
    let mut prior = prior_of(&blooms());
    assert!(tell(&mut prior, "be brief"));
    assert_eq!(prior[0]["content"][0]["text"], "be brief");
    assert_eq!(prior[0]["content"][1]["text"], "what is here?");
    assert_eq!(prior[4]["content"][0]["text"], "and else?", "only the first turn is told");
}

#[test]
fn an_empty_graft_stitches_nothing() {
    let (home, _held) = home_in_tempdir();
    let (cwd, path) = begun(&home, "ses_empty");
    assert_eq!(graft(&[], &into(&path, "ses_empty", &cwd)).unwrap(), 0);
    assert_eq!(read_entries(&path).len(), 1);
}

#[test]
fn a_graft_is_stitched_once_each_entry_chained_to_the_last() {
    let (home, _held) = home_in_tempdir();
    let session = "00000000-0000-4000-8000-000000000001";
    let (cwd, path) = begun(&home, session);
    assert_eq!(graft(&prior_of(&blooms()), &into(&path, session, &cwd)).unwrap(), 3, "every reply is written");
    let entries = read_entries(&path);
    let mut parent: Option<String> = None;
    for entry in entries.iter().skip(1) {
        assert_eq!(entry["parentUuid"].as_str().map(String::from), parent);
        parent = entry["uuid"].as_str().map(String::from);
    }
    assert!(entries.iter().filter(|e| e["type"] == "assistant").all(|e| e["message"]["model"] == CELL_MODEL), "a stitched reply is the cell's model's");
    let tool_use = entries.iter().find(|l| l["message"]["content"][0]["type"] == "tool_use").expect("the tendril is a tool use");
    assert_eq!(tool_use["message"]["content"][0]["name"], "mcp__hum__bash");
    assert_eq!(graft(&prior_of(&blooms()), &into(&path, session, &cwd)).unwrap(), 0, "a transcript that holds the blooms is left as it is");
}

#[test]
fn a_graft_ends_in_grasps_thinking_aside() {
    assert!(!ends_in_grasps(&blooms()), "it ends in words");
    assert!(ends_in_grasps(&delivered(blooms())));
    let mut thought = delivered(blooms());
    thought.last_mut().unwrap().grew.as_mut().unwrap().push(petal(json!({"kind": "sepal", "text": "hm"})));
    assert!(ends_in_grasps(&thought), "thinking aside");
    assert!(!ends_in_grasps(&[]));
}

#[test]
fn a_graft_ending_in_tool_results_keeps_them_last() {
    let (home, _held) = home_in_tempdir();
    let session = "00000000-0000-4000-8000-000000000002";
    let (cwd, path) = begun(&home, session);
    graft(&prior_of(&delivered(blooms())), &into(&path, session, &cwd)).unwrap();
    let last = read_entries(&path).pop().unwrap();
    assert_eq!(last["type"], "user");
    assert_eq!(last["message"]["content"][0]["tool_use_id"], "check_17");
}

#[test]
fn tool_results_a_held_transcript_lacks_are_stitched_on() {
    let (home, _held) = home_in_tempdir();
    let session = "00000000-0000-4000-8000-000000000003";
    let (cwd, path) = begun(&home, session);
    graft(&prior_of(&blooms()), &into(&path, session, &cwd)).unwrap();
    let before = read_entries(&path).len();
    assert_eq!(graft(&prior_of(&delivered(blooms())), &into(&path, session, &cwd)).unwrap(), 1, "the late call is written");
    let entries = read_entries(&path);
    assert_eq!(entries.len(), before + 2, "only the late call and its result");
    assert_eq!(entries[before]["message"]["content"][0]["id"], "check_17");
    assert_eq!(entries[before + 1]["message"]["content"][0]["tool_use_id"], "check_17");
    assert_eq!(graft(&prior_of(&delivered(blooms())), &into(&path, session, &cwd)).unwrap(), 0, "held results are not stitched twice");
}

#[test]
fn the_continue_line_opens_no_turn() {
    let (home, _held) = home_in_tempdir();
    let session = "00000000-0000-4000-8000-000000000004";
    let (cwd, path) = begun(&home, session);
    graft(&prior_of(&delivered(blooms())), &into(&path, session, &cwd)).unwrap();
    let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
    use std::io::Write;
    for entry in [
        json!({"type": "assistant", "uuid": "s-1", "message": {"role": "assistant", "model": "<synthetic>", "content": [{"type": "text", "text": "No response requested."}]}}),
        json!({"type": "user", "uuid": "s-2", "message": {"role": "user", "content": claude_cli::stream::CONTINUE}}),
        json!({"type": "assistant", "uuid": "s-3", "message": {"role": "assistant", "content": [{"type": "text", "text": "Job 17 is done."}]}}),
    ] {
        writeln!(file, "{entry}").unwrap();
    }
    let before = read_entries(&path).len();
    let mut grown = delivered(blooms());
    grown.last_mut().unwrap().grew.as_mut().unwrap().push(petal(json!({"kind": "text", "text": "Job 17 is done."})));
    assert_eq!(graft(&prior_of(&grown), &into(&path, session, &cwd)).unwrap(), 0, "the transcript holds every turn");
    assert_eq!(read_entries(&path).len(), before);
    grown.push(Bloom {
        content: Some(vec![petal(json!({"kind": "text", "text": "and now?"}))]),
        grew: Some(vec![petal(json!({"kind": "text", "text": "Now this."}))]),
    });
    assert_eq!(graft(&prior_of(&grown), &into(&path, session, &cwd)).unwrap(), 1, "a turn grown elsewhere is still stitched");
    assert_eq!(read_entries(&path).last().unwrap()["message"]["content"][0]["text"], "Now this.");
}

#[test]
fn a_delivery_is_stitched_on_though_the_transcript_holds_answers_the_client_never_saw() {
    let (home, _held) = home_in_tempdir();
    let session = "00000000-0000-4000-8000-000000000005";
    let (cwd, path) = begun(&home, session);
    graft(&prior_of(&held_with(vec![
        json!({"kind": "tendril", "callId": "toolu_lookup", "name": "lookup", "args": {"q": "paris"}}),
        json!({"kind": "grasp", "callId": "toolu_lookup", "result": "18C"}),
    ])), &into(&path, session, &cwd)).unwrap();
    let before = read_entries(&path).len();
    assert_eq!(graft(&prior_of(&delivered(blooms())), &into(&path, session, &cwd)).unwrap(), 1, "the server's own call does not hide the delivery");
    let entries = read_entries(&path);
    assert_eq!(entries.len(), before + 2);
    assert_eq!(entries[before + 1]["message"]["content"][0]["tool_use_id"], "check_17");
}

#[test]
fn an_answer_that_came_after_the_nest_gave_up_is_stitched_on() {
    let (home, _held) = home_in_tempdir();
    let session = "00000000-0000-4000-8000-000000000006";
    let (cwd, path) = begun(&home, session);
    graft(&prior_of(&held_with(vec![
        json!({"kind": "tendril", "callId": "toolu_9", "name": "zsh_check", "args": {"id": 17}}),
        json!({"kind": "grasp", "callId": "toolu_9", "result": "MCP error -32000: tendril-result for callId r-9 never came", "isError": true}),
    ])), &into(&path, session, &cwd)).unwrap();
    let before = read_entries(&path).len();
    assert_eq!(graft(&prior_of(&delivered(blooms())), &into(&path, session, &cwd)).unwrap(), 1);
    assert_eq!(read_entries(&path)[before + 1]["message"]["content"][0]["content"], words("job 17 finished (exit 0)"));
}

#[test]
fn a_late_answer_to_a_call_claude_holds_an_answer_for_is_stitched_as_its_own_call() {
    let (home, _held) = home_in_tempdir();
    let session = "00000000-0000-4000-8000-000000000007";
    let (cwd, path) = begun(&home, session);
    let gave_up = json!({"kind": "grasp", "callId": "toolu_9", "result": "MCP error -32000: never came", "isError": true});
    let call = json!({"kind": "tendril", "callId": "toolu_9", "name": "zsh_check", "args": {"id": 17}});
    graft(&prior_of(&held_with(vec![call.clone(), gave_up.clone()])), &into(&path, session, &cwd)).unwrap();
    let before = read_entries(&path).len();
    assert_eq!(graft(&prior_of(&held_with(vec![call.clone(), gave_up])), &into(&path, session, &cwd)).unwrap(), 0, "the same call answered alike is held");
    let answered = json!({"kind": "grasp", "callId": "toolu_9", "result": "job 17 finished"});
    assert_eq!(graft(&prior_of(&held_with(vec![call, answered])), &into(&path, session, &cwd)).unwrap(), 1);
    let entries = read_entries(&path);
    let id = entries[before]["message"]["content"][0]["id"].as_str().unwrap().to_owned();
    assert_ne!(id, "toolu_9", "a call takes one answer, so the late one is a call of its own");
    assert_eq!(entries[before + 1]["message"]["content"][0]["tool_use_id"], id);
    assert_eq!(entries[before + 1]["message"]["content"][0]["content"], words("job 17 finished"));
}

#[test]
fn a_transcript_says_which_system_prompt_it_was_told_last() {
    let (home, _held) = home_in_tempdir();
    let session = "00000000-0000-4000-8000-000000000008";
    let (cwd, path) = begun(&home, session);
    assert_eq!(told(&path), None);
    let mut prior = prior_of(&blooms());
    assert!(tell(&mut prior, &claude_cli::instructions("be brief")));
    graft(&prior, &into(&path, session, &cwd)).unwrap();
    assert_eq!(told(&path).as_deref(), Some("be brief"));
}
