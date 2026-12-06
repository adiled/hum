use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde_json::{Value, json};
use thrum_core::{Grain, Petal, PetalKind, PromptBody};

pub fn attachment(grain: &Grain) -> String {
    let at = grain.url.as_deref().map(|u| format!(" ({u})")).unwrap_or_default();
    format!("[attachment: kind={} media_type={}{at}]", grain.kind, grain.media_type)
}

fn grain_block(grain: &Grain) -> Value {
    match (grain.kind.as_str(), &grain.data, &grain.url) {
        ("image", Some(data), _) => json!({
            "type": "image",
            "source": { "type": "base64", "media_type": grain.media_type, "data": data }
        }),
        ("image", None, Some(url)) => json!({
            "type": "image",
            "source": { "type": "url", "url": url }
        }),
        _ => json!({ "type": "text", "text": attachment(grain) }),
    }
}

pub fn said(petals: &[Petal]) -> Vec<Value> {
    petals
        .iter()
        .filter_map(|p| match (p.kind.as_str(), &p.text, &p.grain) {
            ("text", Some(text), _) => Some(json!({ "type": "text", "text": text })),
            ("pollen", _, Some(grain)) => Some(grain_block(grain)),
            _ => None,
        })
        .collect()
}

pub const CONTINUE: &str = "Tool results came back after your turn ended. If a \"No response requested.\" sits between them and this line, the session added it when it resumed; you did not say it. Continue from where you left off.";

fn prompt_for_claude(tone: &Value, told: &mut Option<String>) -> Option<String> {
    let body: PromptBody = serde_json::from_value(tone.clone()).ok()?;
    let system = body.system_prompt.filter(|s| !s.is_empty());
    let petals = body.content.filter(|c| !c.is_empty()).unwrap_or_else(|| {
        body.text.into_iter().map(|t| Petal { kind: PetalKind::Text.as_str().into(), text: Some(t), ..Petal::default() }).collect()
    });
    let mut content = said(&petals);
    if content.is_empty() {
        content.push(json!({ "type": "text", "text": CONTINUE }));
    }
    if let Some(system) = system
        && told.as_deref() != Some(system.as_str())
    {
        content.insert(0, json!({ "type": "text", "text": crate::instructions(&system) }));
        *told = Some(system);
    }
    Some(json!({ "type": "user", "message": { "role": "user", "content": content } }).to_string())
}

fn answer_for_claude(tone: &Value) -> Option<String> {
    let call_id = tone.get("callId").and_then(Value::as_str)?;
    let grasped = crate::reach::ToolResult::of(tone);
    let mut answered = json!({ "type": "tool_result", "tool_use_id": call_id, "content": grasped.said_to_claude() });
    if grasped.is_error {
        answered["is_error"] = Value::Bool(true);
    }
    Some(json!({ "type": "user", "message": { "role": "user", "content": [answered] } }).to_string())
}

fn interrupt_for_claude(tone: &Value) -> String {
    let rid = tone.get("rid").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(thrum_core::rid);
    json!({ "type": "control_request", "request_id": rid, "request": { "subtype": "interrupt" } }).to_string()
}

pub fn heard(tone: &Value, told: &mut Option<String>) -> Option<String> {
    match tone.get("chi").and_then(Value::as_str)? {
        "prompt" => prompt_for_claude(tone, told),
        "tendril-result" => answer_for_claude(tone),
        "cancel" => Some(interrupt_for_claude(tone)),
        _ => None,
    }
}

#[derive(Clone, Default)]
pub struct Turning {
    pub interrupted: Arc<AtomicBool>,
    pub growing: Arc<AtomicBool>,
    pub backgrounded: Arc<AtomicUsize>,
}

pub fn summed(taken: Value, more: Value) -> Value {
    match (taken, more) {
        (Value::Object(mut taken), Value::Object(more)) => {
            for (key, value) in more {
                let sum = summed(taken.remove(&key).unwrap_or(Value::Null), value);
                taken.insert(key, sum);
            }
            Value::Object(taken)
        }
        (Value::Number(a), Value::Number(b)) => match (a.as_u64(), b.as_u64()) {
            (Some(a), Some(b)) => json!(a + b),
            _ => json!(a.as_f64().unwrap_or_default() + b.as_f64().unwrap_or_default()),
        },
        (Value::Null, more) => more,
        (_, more) => more,
    }
}

pub struct Grower {
    shaped: bool,
    turning: Turning,
    nectar: Value,
    open: BTreeMap<u64, PetalKind>,
    base: u64,
    top: u64,
    held: String,
    listed: Option<Value>,
    own_calls: HashMap<String, (String, Value)>,
}

fn unfurl(petal: u64, kind: PetalKind, grew: Value) -> Value {
    let mut tone = json!({ "chi": "unfurl", "petal": petal, "kind": kind.as_str() });
    if let (Some(tone), Value::Object(grew)) = (tone.as_object_mut(), grew) {
        tone.extend(grew);
    }
    tone
}

fn kind_of_block(block: Option<&str>) -> Option<PetalKind> {
    match block {
        Some("text") => Some(PetalKind::Text),
        Some("thinking" | "redacted_thinking") => Some(PetalKind::Sepal),
        Some("tool_use") => Some(PetalKind::Tendril),
        _ => None,
    }
}

fn reason_to_wilt(stop_reason: Option<&str>) -> &'static str {
    match stop_reason {
        Some("max_tokens") => "max_tokens",
        Some("refusal") => "refusal",
        _ => "stop",
    }
}

impl Grower {
    pub fn new(shaped: bool, turning: Turning) -> Self {
        Self {
            shaped,
            turning,
            nectar: Value::Null,
            open: BTreeMap::new(),
            base: 0,
            top: 0,
            held: String::new(),
            listed: None,
            own_calls: HashMap::new(),
        }
    }

    fn shown(&self, kind: PetalKind) -> bool {
        kind != PetalKind::Tendril && !(self.shaped && kind == PetalKind::Text)
    }

    fn ready(&mut self, init: &Value) -> Vec<Value> {
        let tools = init.get("tools").cloned().unwrap_or(json!([]));
        if self.listed.as_ref() == Some(&tools) {
            return vec![];
        }
        self.listed = Some(tools.clone());
        vec![json!({
            "chi": "pulse",
            "kind": "cell-ready",
            "cell": init.get("session_id").cloned().unwrap_or(Value::Null),
            "model": init.get("model").cloned().unwrap_or(Value::Null),
            "tools": tools,
        })]
    }

    fn notes_own_calls(&mut self, reply: &Value) {
        for part in reply.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
            let name = part.get("name").and_then(Value::as_str).unwrap_or_default();
            if part.get("type").and_then(Value::as_str) == Some("tool_use") && !name.starts_with("mcp__") {
                let call_id = part.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
                self.own_calls.insert(call_id, (name.to_owned(), part.get("input").cloned().unwrap_or(json!({}))));
            }
        }
    }

    fn tells_own_calls(&mut self, answers: &Value) -> Vec<Value> {
        let Some(parts) = answers.pointer("/message/content").and_then(Value::as_array) else { return vec![] };
        parts
            .iter()
            .filter(|p| p.get("type").and_then(Value::as_str) == Some("tool_result"))
            .filter_map(|p| {
                let call_id = p.get("tool_use_id").and_then(Value::as_str)?;
                let (name, args) = self.own_calls.remove(call_id)?;
                Some(json!({
                    "chi": "tendril-info",
                    "callId": call_id,
                    "name": name,
                    "args": args,
                    "result": crate::transcript::answer_of(p.get("content")),
                    "isError": p.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                }))
            })
            .collect()
    }

    fn took(&mut self, replayed: &Value) {
        let delivery = replayed
            .pointer("/message/content/0/text")
            .and_then(Value::as_str)
            .is_some_and(|text| text.starts_with(crate::reach::BACKGROUND_DONE));
        if delivery {
            let _ = self.turning.backgrounded.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |owed| owed.checked_sub(1));
        }
    }

    fn opens(&mut self, petal: u64, block: &Value) -> Vec<Value> {
        let Some(kind) = kind_of_block(block.pointer("/content_block/type").and_then(Value::as_str)) else { return vec![] };
        self.open.insert(petal, kind);
        self.top = self.top.max(petal + 1);
        if self.shown(kind) { vec![unfurl(petal, kind, json!({}))] } else { vec![] }
    }

    fn grows(&mut self, petal: u64, delta: &Value) -> Vec<Value> {
        let delta = delta.get("delta").cloned().unwrap_or(json!({}));
        match delta.get("type").and_then(Value::as_str).unwrap_or_default() {
            "text_delta" if self.shaped => {
                self.held.push_str(delta.get("text").and_then(Value::as_str).unwrap_or_default());
                vec![]
            }
            "text_delta" => vec![unfurl(petal, PetalKind::Text, json!({ "text": delta.get("text") }))],
            "thinking_delta" => vec![unfurl(petal, PetalKind::Sepal, json!({ "text": delta.get("thinking") }))],
            "signature_delta" => vec![unfurl(petal, PetalKind::Sepal, json!({ "propolis": delta.get("signature") }))],
            _ => vec![],
        }
    }

    fn closes(&mut self, petal: u64) -> Vec<Value> {
        match self.open.remove(&petal) {
            Some(kind) if self.shown(kind) => vec![unfurl(petal, kind, json!({ "closed": true }))],
            _ => vec![],
        }
    }

    fn wilts(&mut self, result: &Value) -> Vec<Value> {
        let subtype = result.get("subtype").and_then(Value::as_str).unwrap_or("success");
        let nectar = summed(std::mem::take(&mut self.nectar), result.get("usage").cloned().unwrap_or(Value::Null));
        let failed = result.get("is_error").and_then(Value::as_bool).unwrap_or(false) || subtype.starts_with("error");
        let interrupted = self.turning.interrupted.swap(false, Ordering::SeqCst);
        if !interrupted && !failed && self.turning.backgrounded.load(Ordering::SeqCst) > 0 {
            self.nectar = nectar;
            return vec![];
        }
        let mut tones = Vec::new();
        if interrupted {
            tones.push(json!({ "chi": "wilt", "reason": "cancel", "subtype": subtype, "nectar": nectar }));
        } else if failed {
            let detail = result
                .get("result")
                .and_then(Value::as_str)
                .or_else(|| result.get("error").and_then(Value::as_str))
                .filter(|s| !s.is_empty())
                .unwrap_or("claude returned an error result with no detail (check auth / model / credit)");
            tones.push(json!({ "chi": "error", "code": "nurse_error", "subtype": subtype, "message": detail, "nectar": nectar }));
        } else {
            if self.shaped {
                let held = std::mem::take(&mut self.held);
                let words = result.get("structured_output").filter(|v| !v.is_null()).map(Value::to_string).unwrap_or(held);
                tones.push(unfurl(self.top, PetalKind::Text, json!({ "text": words })));
                tones.push(unfurl(self.top, PetalKind::Text, json!({ "closed": true })));
            }
            let reason = reason_to_wilt(result.get("stop_reason").and_then(Value::as_str));
            tones.push(json!({ "chi": "wilt", "reason": reason, "subtype": subtype, "nectar": nectar }));
        }
        self.open.clear();
        self.base = 0;
        self.top = 0;
        self.held.clear();
        self.turning.growing.store(false, Ordering::SeqCst);
        tones
    }

    pub fn grew(&mut self, event: Value) -> Vec<Value> {
        if event.get("parent_tool_use_id").is_some_and(|p| !p.is_null()) {
            return vec![];
        }
        let said = if event.get("type").and_then(Value::as_str) == Some("stream_event") {
            event.get("event").cloned().unwrap_or(event)
        } else {
            event
        };
        let petal = said.get("index").and_then(Value::as_u64).map(|i| self.base + i);
        match (said.get("type").and_then(Value::as_str).unwrap_or_default(), petal) {
            ("system", _) if said.get("subtype").and_then(Value::as_str) == Some("init") => self.ready(&said),
            ("message_start", _) => {
                self.base = self.top;
                vec![]
            }
            ("assistant", _) => {
                self.notes_own_calls(&said);
                vec![]
            }
            ("user", _) if said.get("isReplay").and_then(Value::as_bool) == Some(true) => {
                self.took(&said);
                vec![]
            }
            ("user", _) => self.tells_own_calls(&said),
            ("content_block_start", Some(petal)) => self.opens(petal, &said),
            ("content_block_delta", Some(petal)) => self.grows(petal, &said),
            ("content_block_stop", Some(petal)) => self.closes(petal),
            ("result", _) => self.wilts(&said),
            _ => vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(v: Value) -> Value {
        json!({ "type": "stream_event", "event": v })
    }

    #[test]
    fn a_prompt_is_heard_as_a_user_message_told_its_system_prompt_when_it_changes() {
        let prompt = |system: &str| json!({
            "chi": "prompt", "sid": "s", "systemPrompt": system,
            "content": [
                { "kind": "text", "text": "what is this?" },
                { "kind": "pollen", "grain": { "kind": "image", "mediaType": "image/png", "data": "AAAA" } },
            ],
        });
        let mut told = None;
        let first: Value = serde_json::from_str(&heard(&prompt("be brief"), &mut told).unwrap()).unwrap();
        let parts = first["message"]["content"].as_array().unwrap();
        assert_eq!(crate::instructed(parts[0]["text"].as_str().unwrap()), Some("be brief"));
        assert_eq!(parts[1]["text"], "what is this?");
        assert_eq!(parts[2]["source"]["media_type"], "image/png");
        let again: Value = serde_json::from_str(&heard(&prompt("be brief"), &mut told).unwrap()).unwrap();
        assert_eq!(again["message"]["content"][0]["text"], "what is this?", "told once");
        let changed: Value = serde_json::from_str(&heard(&prompt("be terse"), &mut told).unwrap()).unwrap();
        assert_eq!(crate::instructed(changed["message"]["content"][0]["text"].as_str().unwrap()), Some("be terse"));
        assert_eq!(told.as_deref(), Some("be terse"));
    }

    #[test]
    fn a_prompt_with_no_words_is_heard_as_the_continue_line() {
        let mut none = None;
        let on: Value = serde_json::from_str(&heard(&json!({ "chi": "prompt", "sid": "s", "graft": [] }), &mut none).unwrap()).unwrap();
        assert_eq!(on["type"], "user");
        assert_eq!(on["message"]["content"], json!([{ "type": "text", "text": CONTINUE }]));
    }

    #[test]
    fn an_answer_and_a_cancel_are_heard_as_claude_says_them() {
        let mut none = None;
        let answer: Value = serde_json::from_str(&heard(&json!({ "chi": "tendril-result", "callId": "toolu_1", "output": "42" }), &mut none).unwrap()).unwrap();
        assert_eq!(answer["message"]["content"][0]["tool_use_id"], "toolu_1");
        assert_eq!(answer["message"]["content"][0]["content"], json!([{ "type": "text", "text": "42" }]));
        let stop: Value = serde_json::from_str(&heard(&json!({ "chi": "cancel", "rid": "r-1" }), &mut none).unwrap()).unwrap();
        assert_eq!(stop, json!({ "type": "control_request", "request_id": "r-1", "request": { "subtype": "interrupt" } }));
        let unnamed: Value = serde_json::from_str(&heard(&json!({ "chi": "cancel" }), &mut none).unwrap()).unwrap();
        assert_eq!(unnamed["request"]["subtype"], "interrupt", "a cancel with no rid still interrupts");
    }

    #[test]
    fn an_answer_outside_the_reach_carries_its_images_and_its_error() {
        let mut none = None;
        let answer: Value = serde_json::from_str(&heard(&json!({ "chi": "tendril-result", "callId": "toolu_2", "isError": true, "result": [
            { "kind": "text", "text": "see" },
            { "kind": "pollen", "grain": { "kind": "image", "mediaType": "image/png", "data": "AAAA" } },
        ] }), &mut none).unwrap()).unwrap();
        let result = &answer["message"]["content"][0];
        assert_eq!(result["is_error"], true);
        assert_eq!(result["content"][0], json!({ "type": "text", "text": "see" }));
        assert_eq!(result["content"][1]["source"], json!({ "type": "base64", "media_type": "image/png", "data": "AAAA" }));
    }

    #[test]
    fn petals_are_numbered_through_the_bloom_across_claudes_messages() {
        let mut g = Grower::new(false, Default::default());
        let mut petals = Vec::new();
        for e in [
            ev(json!({ "type": "message_start" })),
            ev(json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "thinking" } })),
            ev(json!({ "type": "content_block_stop", "index": 0 })),
            ev(json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "tool_use" } })),
            ev(json!({ "type": "content_block_stop", "index": 1 })),
            ev(json!({ "type": "message_start" })),
            ev(json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text" } })),
            ev(json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "done" } })),
            ev(json!({ "type": "content_block_stop", "index": 0 })),
        ] {
            petals.extend(g.grew(e).iter().map(|t| (t["kind"].as_str().unwrap().to_owned(), t["petal"].as_u64().unwrap())));
        }
        assert_eq!(petals.first().unwrap(), &("sepal".to_owned(), 0));
        assert!(petals.iter().filter(|(kind, _)| kind == "text").all(|(_, petal)| *petal == 2), "{petals:?}");
        g.grew(json!({ "type": "result", "subtype": "success" }));
        let next = g.grew(ev(json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text" } })));
        assert_eq!(next[0]["petal"], 0, "the next bloom counts from its own start");
    }

    #[test]
    fn a_cell_is_ready_once_for_each_set_of_tools() {
        let mut g = Grower::new(false, Default::default());
        let init = |tools: Value| json!({ "type": "system", "subtype": "init", "session_id": "s", "model": "m", "tools": tools });
        assert_eq!(g.grew(init(json!(["a"])))[0]["kind"], "cell-ready");
        assert!(g.grew(init(json!(["a"]))).is_empty(), "a turn's init with the same tools says nothing");
        assert_eq!(g.grew(init(json!(["a", "b"])))[0]["tools"], json!(["a", "b"]));
    }

    #[test]
    fn claudes_own_tool_calls_are_told_whole_once_answered_and_a_subagents_are_its_own() {
        let mut g = Grower::new(false, Default::default());
        let used = |id: &str, name: &str| json!({ "type": "assistant", "parent_tool_use_id": null, "message": { "content": [
            { "type": "tool_use", "id": id, "name": name, "input": { "q": 1 } },
        ] } });
        let answered = |id: &str, parent: Value| json!({ "type": "user", "parent_tool_use_id": parent, "message": { "content": [
            { "type": "tool_result", "tool_use_id": id, "content": [{ "type": "text", "text": "the report" }] },
        ] } });
        assert!(g.grew(used("toolu_a", "Agent")).is_empty());
        assert!(g.grew(used("toolu_h", "mcp__hum__bash")).is_empty());
        assert!(g.grew(answered("toolu_h", Value::Null)).is_empty(), "the bloom's own tools are told by the reach");
        let mut inside = used("toolu_s", "WebSearch");
        inside["parent_tool_use_id"] = json!("toolu_a");
        assert!(g.grew(inside).is_empty());
        assert!(g.grew(answered("toolu_s", json!("toolu_a"))).is_empty(), "a subagent's calls stay inside it");
        let told = g.grew(answered("toolu_a", Value::Null));
        assert_eq!(told, vec![json!({ "chi": "tendril-info", "callId": "toolu_a", "name": "Agent", "args": { "q": 1 }, "result": "the report", "isError": false })]);
    }

    #[test]
    fn an_interrupted_turn_wilts_as_cancelled() {
        let interrupted = Arc::new(AtomicBool::new(true));
        let mut g = Grower::new(false, Turning { interrupted: interrupted.clone(), ..Turning::default() });
        let tones = g.grew(json!({ "type": "result", "subtype": "error_during_execution", "is_error": true, "usage": { "input_tokens": 9 } }));
        assert_eq!(tones, vec![json!({ "chi": "wilt", "reason": "cancel", "subtype": "error_during_execution", "nectar": { "input_tokens": 9 } })]);
        assert!(!interrupted.load(Ordering::SeqCst), "one interrupt wilts one turn");
        let next = g.grew(json!({ "type": "result", "subtype": "success", "stop_reason": "end_turn" }));
        assert_eq!(next[0]["reason"], "stop");
    }

    #[test]
    fn claude_events_grow_as_petals_and_wilt_with_nectar() {
        let mut g = Grower::new(false, Default::default());
        let mut tones = Vec::new();
        for e in [
            json!({ "type": "system", "subtype": "init", "session_id": "sess", "model": "m", "tools": [] }),
            ev(json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "thinking" } })),
            ev(json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "thinking_delta", "thinking": "hmm" } })),
            ev(json!({ "type": "content_block_stop", "index": 0 })),
            ev(json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "tool_use" } })),
            ev(json!({ "type": "content_block_stop", "index": 1 })),
            ev(json!({ "type": "content_block_start", "index": 2, "content_block": { "type": "text" } })),
            ev(json!({ "type": "content_block_delta", "index": 2, "delta": { "type": "text_delta", "text": "hi" } })),
            ev(json!({ "type": "content_block_stop", "index": 2 })),
            json!({ "type": "result", "subtype": "success", "stop_reason": "max_tokens", "usage": { "input_tokens": 3 } }),
        ] {
            tones.extend(g.grew(e));
        }
        assert_eq!(tones[0]["kind"], "cell-ready");
        let kinds: Vec<&str> = tones.iter().filter(|t| t["chi"] == "unfurl").map(|t| t["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["sepal", "sepal", "sepal", "text", "text", "text"], "a tool use unfurls nothing");
        let wilt = tones.last().unwrap();
        assert_eq!(wilt["chi"], "wilt");
        assert_eq!(wilt["reason"], "max_tokens");
        assert_eq!(wilt["nectar"]["input_tokens"], 3);
    }

    #[test]
    fn a_shaped_bloom_answers_in_its_shape_alone() {
        let mut g = Grower::new(true, Default::default());
        let mut tones = Vec::new();
        for e in [
            ev(json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text" } })),
            ev(json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "Here you go:" } })),
            ev(json!({ "type": "content_block_stop", "index": 0 })),
            json!({ "type": "result", "subtype": "success", "structured_output": { "color": "blue" } }),
        ] {
            tones.extend(g.grew(e));
        }
        let words: String = tones.iter().filter_map(|t| t["text"].as_str()).collect();
        assert_eq!(words, r#"{"color":"blue"}"#);
    }

    #[test]
    fn an_error_result_errs_with_claudes_reason() {
        let mut g = Grower::new(false, Default::default());
        let tones = g.grew(json!({ "type": "result", "subtype": "success", "is_error": true, "result": "Not logged in" }));
        assert_eq!(tones[0]["chi"], "error");
        assert_eq!(tones[0]["message"], "Not logged in");
    }

    #[test]
    fn a_bloom_waits_for_what_it_ran_in_the_background_and_takes_all_its_turns_nectar() {
        let turning = Turning::default();
        turning.backgrounded.store(1, Ordering::SeqCst);
        turning.growing.store(true, Ordering::SeqCst);
        let mut g = Grower::new(false, turning.clone());
        assert!(g.grew(json!({ "type": "result", "subtype": "success", "usage": { "input_tokens": 3 } })).is_empty(), "held while a call is out");
        assert!(turning.growing.load(Ordering::SeqCst));
        g.grew(json!({ "type": "user", "isReplay": true, "message": { "content": [{ "type": "text", "text": "a prompt" }] } }));
        assert_eq!(turning.backgrounded.load(Ordering::SeqCst), 1, "only a delivery counts");
        g.grew(json!({ "type": "user", "isReplay": true, "message": { "content": [{ "type": "text", "text": format!("{} bash, call c.", crate::reach::BACKGROUND_DONE) }] } }));
        assert_eq!(turning.backgrounded.load(Ordering::SeqCst), 0);
        let wilt = g.grew(json!({ "type": "result", "subtype": "success", "usage": { "input_tokens": 4, "output_tokens": 1 } }));
        assert_eq!(wilt, vec![json!({ "chi": "wilt", "reason": "stop", "subtype": "success", "nectar": { "input_tokens": 7, "output_tokens": 1 } })]);
        assert!(!turning.growing.load(Ordering::SeqCst));
    }
}
