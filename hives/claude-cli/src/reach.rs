use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use serde_json::{Value, json};
use thrum_core::{Petal, PetalKind};

pub const SERVER: &str = "hum";
pub const WAIT: Duration = Duration::from_millis(thrum_core::BASH_TIMEOUT_MOST_MS + 30_000);
pub const WORDS_MOST: usize = 45_000;
pub const TOKENS_MOST: usize = 4 * WORDS_MOST;
const CUT_NOTE_ROOM: usize = 240;
pub const READ_RESULT: &str = "read_result";
pub const KEPT_RESULTS_MOST: usize = 16;
pub const ASK: &str = "AskUserQuestion";
pub const CHECK_BACKGROUND: &str = "check_background";
pub const STOP_BACKGROUND: &str = "stop_background";
const PROTOCOL_VERSION: &str = "2024-11-05";
const INTRODUCED: &str = "hum-introduced";
const REACHED_BEFORE: &str = "A tool this conversation reached for before.";
pub const BACKGROUND: &str = "run_in_background";
pub const BACKGROUND_DONE: &str = "A call you ran in the background is in:";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

impl ToolDef {
    pub fn parse(v: &Value) -> Option<ToolDef> {
        let name = v.get("name").and_then(Value::as_str).filter(|n| !n.is_empty())?.to_string();
        let description = v.get("description").and_then(Value::as_str).unwrap_or("").to_string();
        let input_schema = match v.get("inputSchema").or_else(|| v.get("parameters")) {
            Some(s) if s.is_object() => s.clone(),
            _ => json!({ "type": "object", "properties": {} }),
        };
        Some(ToolDef { name, description, input_schema })
    }

    pub fn all_in(tools: &[Value]) -> Vec<ToolDef> {
        tools.iter().filter_map(ToolDef::parse).collect()
    }

    pub fn of_tone(tone: &Value) -> Vec<ToolDef> {
        let mut tools = ToolDef::all_in(tone.get("tools").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default());
        let reached = tone
            .get("graft")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|bloom| bloom.get("grew").and_then(Value::as_array))
            .flatten()
            .filter(|petal| petal.get("kind").and_then(Value::as_str) == Some(thrum_core::PetalKind::Tendril.as_str()))
            .filter_map(|petal| petal.get("name").and_then(Value::as_str));
        for name in reached {
            if !name.is_empty() && !tools.iter().any(|tool| tool.name == name) {
                tools.push(ToolDef {
                    name: name.to_owned(),
                    description: REACHED_BEFORE.to_owned(),
                    input_schema: json!({ "type": "object", "properties": {} }),
                });
            }
        }
        tools
    }

    fn listed(&self) -> Value {
        let mut schema = self.input_schema.clone();
        if !schema.get("properties").is_some_and(Value::is_object) {
            schema["properties"] = json!({});
        }
        schema["properties"][BACKGROUND] = json!({
            "type": "boolean",
            "description": "Run this call in the background: you are told at once that it started, and its result comes to you as a message once it is in.",
        });
        json!({ "name": self.name, "description": self.description, "inputSchema": schema })
    }
}

#[derive(Debug, Clone, Default)]
pub struct ToolResult {
    pub petals: Vec<Petal>,
    pub is_error: bool,
}

fn worded(text: &str) -> Petal {
    Petal { kind: PetalKind::Text.as_str().into(), text: Some(text.to_owned()), ..Petal::default() }
}

fn petals_of(result: &Value) -> Option<Vec<Petal>> {
    let petals: Vec<Petal> = serde_json::from_value(result.clone()).ok()?;
    let said = |p: &Petal| p.kind == PetalKind::Text.as_str() || p.kind == PetalKind::Pollen.as_str();
    (!petals.is_empty() && petals.iter().all(said)).then_some(petals)
}

pub fn escaped_width(c: char) -> usize {
    match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        c if (c as u32) < 0x20 => 6,
        c => c.len_utf8(),
    }
}

pub fn escaped_len(text: &str) -> usize {
    text.chars().map(escaped_width).sum()
}

pub fn cut(text: &str, most: usize, readable_as: Option<&str>) -> String {
    if escaped_len(text) <= most {
        return text.to_owned();
    }
    let room = most.saturating_sub(CUT_NOTE_ROOM);
    let taken = |chars: &mut dyn Iterator<Item = char>, room: usize| -> (Vec<char>, usize) {
        let mut used = 0;
        let kept: Vec<char> = chars.take_while(|c| { used += escaped_width(*c); used <= room }).collect();
        let width = kept.iter().copied().map(escaped_width).sum();
        (kept, width)
    };
    let (head, head_width) = taken(&mut text.chars(), room / 3);
    let (mut tail, _) = taken(&mut text.chars().rev(), room - head_width);
    tail.reverse();
    let dropped = text.chars().count() - head.len() - tail.len();
    let lines = text.lines().count();
    let first = head.iter().filter(|c| **c == '\n').count() + 1;
    let last = lines.saturating_sub(tail.iter().filter(|c| **c == '\n').count()).max(first);
    let note = match readable_as {
        Some(key) => format!("[… {dropped} chars cut: lines {first}–{last} of {lines}. {READ_RESULT} with callId \"{key}\" and offset {first} reads them …]"),
        None => format!("[… {dropped} chars cut: lines {first}–{last} of {lines} …]"),
    };
    format!("{}\n{note}\n{}", head.iter().collect::<String>(), tail.iter().collect::<String>())
}

pub fn page_of(full: &str, offset: usize, limit: Option<usize>) -> String {
    let lines: Vec<&str> = full.lines().collect();
    let first = offset.max(1);
    if first > lines.len() {
        return format!("[offset {first} is past the last line, {}]", lines.len());
    }
    let room = WORDS_MOST.saturating_sub(CUT_NOTE_ROOM);
    let mut used = 0;
    let mut page = Vec::new();
    for line in lines.iter().skip(first - 1).take(limit.unwrap_or(usize::MAX)) {
        let width = escaped_len(line) + 2;
        if !page.is_empty() && used + width > room {
            break;
        }
        used += width;
        page.push(cut(line, room, None));
    }
    let last = first + page.len() - 1;
    let more = if last < lines.len() { format!("offset {} reads on", last + 1) } else { "the last".to_owned() };
    format!("{}\n[lines {first}–{last} of {}; {more}]", page.join("\n"), lines.len())
}

impl ToolResult {
    pub fn of(tone: &Value) -> ToolResult {
        let mut result = ToolResult::uncut(tone);
        result.fit(None);
        result
    }

    pub fn fit(&mut self, readable_as: Option<&str>) -> Vec<(String, String)> {
        let room = WORDS_MOST / self.petals.iter().filter(|p| p.text.is_some()).count().max(1);
        let mut kept = Vec::new();
        for (n, text) in self.petals.iter_mut().filter_map(|p| p.text.as_mut()).enumerate() {
            if escaped_len(text) <= room {
                continue;
            }
            let key = readable_as.map(|id| if n == 0 { id.to_owned() } else { format!("{id}/{}", n + 1) });
            let full = std::mem::take(text);
            *text = cut(&full, room, key.as_deref());
            kept.extend(key.map(|key| (key, full)));
        }
        kept
    }

    pub fn uncut(tone: &Value) -> ToolResult {
        let is_error = tone.get("isError").and_then(Value::as_bool).unwrap_or(false);
        let result = tone.get("result").filter(|r| !r.is_null());
        let output = tone.get("output").and_then(Value::as_str).filter(|o| !o.is_empty());
        let petals = match (result.and_then(petals_of), output, result) {
            (Some(petals), _, _) => petals,
            (None, Some(output), _) => vec![worded(output)],
            (None, None, Some(Value::String(result))) => vec![worded(result)],
            (None, None, Some(result)) => vec![worded(&result.to_string())],
            (None, None, None) => Vec::new(),
        };
        ToolResult { petals, is_error }
    }

    pub fn words(&self) -> String {
        self.petals.iter().filter_map(|p| p.text.as_deref()).collect::<Vec<_>>().join("\n")
    }

    pub fn said_to_claude(&self) -> Vec<Value> {
        let said: Vec<Value> = crate::stream::said(&self.petals)
            .into_iter()
            .filter(|part| part.get("text").and_then(Value::as_str) != Some(""))
            .collect();
        if said.is_empty() { vec![json!({ "type": "text", "text": "(no output)" })] } else { said }
    }

    fn for_claude(&self) -> Value {
        let mut content: Vec<Value> = self
            .petals
            .iter()
            .filter_map(|p| match (p.kind.as_str(), &p.text, &p.grain) {
                ("text", Some(text), _) if !text.is_empty() => Some(json!({ "type": "text", "text": text })),
                ("pollen", _, Some(grain)) => Some(match (grain.kind.as_str(), &grain.data) {
                    ("image", Some(data)) => json!({ "type": "image", "data": data, "mimeType": grain.media_type }),
                    _ => json!({ "type": "text", "text": crate::stream::attachment(grain) }),
                }),
                _ => None,
            })
            .collect();
        if content.is_empty() {
            content.push(json!({ "type": "text", "text": "(no output)" }));
        }
        let mut result = json!({ "content": content });
        if self.is_error
            && let Some(obj) = result.as_object_mut()
        {
            obj.insert("isError".into(), Value::Bool(true));
        }
        result
    }
}

pub enum Asked {
    Answer(String),
    Reach(Value),
    Background { started: String, tendril: Value },
    Ask(Value),
    Stop { answer: String, cancel: Value },
}

struct Backgrounded {
    name: String,
    args: Value,
    output: String,
    shown: usize,
}

pub fn last_of(text: &str, most: usize) -> String {
    if escaped_len(text) <= most {
        return text.to_owned();
    }
    let room = most.saturating_sub(CUT_NOTE_ROOM);
    let mut used = 0;
    let mut kept: Vec<char> = text.chars().rev().take_while(|c| { used += escaped_width(*c); used <= room }).collect();
    kept.reverse();
    let skipped = text.chars().count() - kept.len();
    format!("[… {skipped} earlier chars skipped …]\n{}", kept.into_iter().collect::<String>())
}

pub enum Grasped {
    Answer(String, Value),
    Delivered(String, Value),
    Allowed(String),
    Dropped,
}

fn permitted(request_id: &Value, verdict: Value) -> String {
    json!({ "type": "control_response", "response": { "subtype": "success", "request_id": request_id, "response": verdict } }).to_string()
}

fn questions_of(input: &Value) -> Vec<&str> {
    input.pointer("/questions").and_then(Value::as_array).into_iter().flatten().filter_map(|q| q.get("question")?.as_str()).collect()
}

fn answering(tone: &Value, input: &Value) -> Value {
    let mut answered = input.clone();
    if let Some(answers) = tone.get("result").filter(|r| r.is_object()) {
        answered["answers"] = answers.clone();
        return answered;
    }
    let words = ToolResult::of(tone).words();
    match questions_of(input).as_slice() {
        [only] => answered["answers"] = json!({ *only: words }),
        _ => {
            answered["answers"] = json!({});
            answered["response"] = json!(words);
        }
    }
    answered
}

fn delivered(call_id: &str, name: &str, grasped: &ToolResult) -> String {
    let failed = if grasped.is_error { ", and it failed" } else { "" };
    let mut content = vec![json!({ "type": "text", "text": format!("{BACKGROUND_DONE} {name}, call {call_id}{failed}.") })];
    content.extend(grasped.said_to_claude());
    json!({ "type": "user", "message": { "role": "user", "content": content } }).to_string()
}

struct Reaching {
    request_id: Value,
    id: Value,
    name: String,
    args: Value,
}

#[derive(Default)]
pub struct Reach {
    tools: Vec<ToolDef>,
    reaching: HashMap<String, Reaching>,
    background: HashMap<String, Backgrounded>,
    forgotten: HashSet<String>,
    kept: VecDeque<(String, String)>,
    questions: HashMap<String, (Value, Value)>,
}

fn call_id_schema(what: &str) -> Value {
    json!({
        "type": "object",
        "properties": { "callId": { "type": "string", "description": what } },
        "required": ["callId"],
    })
}

fn check_background_listed() -> Value {
    json!({
        "name": CHECK_BACKGROUND,
        "description": "Shows what a call you ran in the background has put out since you last checked it, while it runs.",
        "inputSchema": call_id_schema("The callId it started as."),
    })
}

fn stop_background_listed() -> Value {
    json!({
        "name": STOP_BACKGROUND,
        "description": "Stops a call you ran in the background; what it had by then comes to you as its result.",
        "inputSchema": call_id_schema("The callId it started as."),
    })
}

fn read_result_listed() -> Value {
    json!({
        "name": READ_RESULT,
        "description": "Reads a tool result that was too long to come whole, a page of its lines at a time: give the callId and the line to start from that its cut names.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "callId": { "type": "string", "description": "The callId the cut names." },
                "offset": { "type": "integer", "description": "The first line to read, from 1." },
                "limit": { "type": "integer", "description": "The most lines to read; a page holds as many as fit when absent." },
            },
            "required": ["callId", "offset"],
        },
    })
}

impl Reach {
    pub fn offering(tools: Vec<ToolDef>) -> Reach {
        Reach { tools, ..Reach::default() }
    }

    pub fn offers_asking(&self) -> bool {
        self.tools.iter().any(|tool| tool.name == ASK)
    }

    fn may_use(&mut self, request_id: Value, request: &Value) -> Asked {
        let tool = request.get("tool_name").and_then(Value::as_str).unwrap_or_default();
        if tool != ASK || !self.offers_asking() {
            let message = format!("no one here answers {tool}; say what you need in your reply instead");
            return Asked::Answer(permitted(&request_id, json!({ "behavior": "deny", "message": message })));
        }
        let call_id = request.get("tool_use_id").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(thrum_core::rid);
        let input = request.get("input").cloned().unwrap_or_else(|| json!({}));
        let tendril = json!({ "chi": "tendril-reach", "callId": call_id, "name": ASK, "args": input });
        self.questions.insert(call_id, (request_id, input));
        Asked::Ask(tendril)
    }

    fn serves_own(&self, name: &str) -> bool {
        !self.tools.iter().any(|tool| tool.name == name)
    }

    fn own_listed(&self) -> Vec<Value> {
        [(READ_RESULT, read_result_listed as fn() -> Value), (CHECK_BACKGROUND, check_background_listed), (STOP_BACKGROUND, stop_background_listed)]
            .into_iter()
            .filter(|(name, _)| self.serves_own(name))
            .map(|(_, listed)| listed())
            .collect()
    }

    pub fn progresses(&mut self, tone: &Value) {
        let Some(call) = tone.get("callId").and_then(Value::as_str).and_then(|id| self.background.get_mut(id)) else { return };
        call.output.push_str(tone.get("output").and_then(Value::as_str).unwrap_or_default());
    }

    fn not_running(call_id: &str) -> Value {
        let note = format!("no call you ran in the background is running under callId \"{call_id}\"");
        json!({ "content": [{ "type": "text", "text": note }], "isError": true })
    }

    fn checked(&mut self, args: &Value) -> Value {
        let call_id = args.get("callId").and_then(Value::as_str).unwrap_or_default();
        let Some(call) = self.background.get_mut(call_id) else { return Self::not_running(call_id) };
        let new = call.output[call.shown..].to_owned();
        call.shown = call.output.len();
        let note = if new.is_empty() {
            format!("{}, call {call_id}, is still running and has put out nothing new.", call.name)
        } else {
            format!("{}, call {call_id}, is still running. New output since you last checked:\n{}", call.name, last_of(&new, WORDS_MOST))
        };
        json!({ "content": [{ "type": "text", "text": note }] })
    }

    fn stopping(&self, request_id: &Value, id: &Value, args: &Value) -> Asked {
        let call_id = args.get("callId").and_then(Value::as_str).unwrap_or_default();
        let Some(call) = self.background.get(call_id) else { return Asked::Answer(answered(request_id, ok(id, Self::not_running(call_id)))) };
        let note = format!("Asked {}, call {call_id}, to stop. What it had by then comes to you as its result.", call.name);
        Asked::Stop {
            answer: answered(request_id, ok(id, json!({ "content": [{ "type": "text", "text": note }] }))),
            cancel: json!({ "chi": "cancel", "callId": call_id }),
        }
    }

    fn keeps(&mut self, results: Vec<(String, String)>) {
        for (key, full) in results {
            self.kept.retain(|(held, _)| *held != key);
            self.kept.push_back((key, full));
        }
        while self.kept.len() > KEPT_RESULTS_MOST {
            self.kept.pop_front();
        }
    }

    fn read_result(&self, args: &Value) -> Value {
        let key = args.get("callId").and_then(Value::as_str).unwrap_or_default();
        let Some((_, full)) = self.kept.iter().find(|(held, _)| held == key) else {
            let note = format!("no result is kept under callId \"{key}\"; this cell keeps the last {KEPT_RESULTS_MOST} it cut");
            return json!({ "content": [{ "type": "text", "text": note }], "isError": true });
        };
        let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(1) as usize;
        let limit = args.get("limit").and_then(Value::as_u64).map(|l| l as usize);
        json!({ "content": [{ "type": "text", "text": page_of(full, offset, limit) }] })
    }

    pub fn forgets_calls(&mut self) {
        self.forgotten.extend(self.background.drain().map(|(call_id, _)| call_id));
        self.forgotten.extend(self.reaching.drain().map(|(call_id, _)| call_id));
        self.forgotten.extend(self.questions.drain().map(|(call_id, _)| call_id));
    }

    pub fn introduced() -> String {
        json!({
            "type": "control_request",
            "request_id": INTRODUCED,
            "request": { "subtype": "initialize", "sdkMcpServers": [SERVER] },
        })
        .to_string()
    }

    pub fn offers(&mut self, tools: Vec<ToolDef>) -> bool {
        let changed = self.tools != tools;
        self.tools = tools;
        changed
    }

    pub fn relisted() -> String {
        json!({
            "type": "control_request",
            "request_id": thrum_core::rid(),
            "request": {
                "subtype": "mcp_message",
                "server_name": SERVER,
                "message": { "jsonrpc": "2.0", "method": "notifications/tools/list_changed" },
            },
        })
        .to_string()
    }

    pub fn asked(&mut self, event: &Value) -> Asked {
        let request_id = event.get("request_id").cloned().unwrap_or(Value::Null);
        let request = event.get("request").cloned().unwrap_or(Value::Null);
        if request.get("subtype").and_then(Value::as_str) == Some("can_use_tool") {
            return self.may_use(request_id, &request);
        }
        if request.get("subtype").and_then(Value::as_str) != Some("mcp_message")
            || request.get("server_name").and_then(Value::as_str) != Some(SERVER)
        {
            return Asked::Answer(refused(&request_id, "this cell answers for its own tools alone"));
        }
        let message = request.get("message").cloned().unwrap_or(Value::Null);
        let Some(id) = message.get("id").cloned() else {
            return Asked::Answer(answered(&request_id, json!({ "jsonrpc": "2.0", "result": {}, "id": 0 })));
        };
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let reply = match message.get("method").and_then(Value::as_str).unwrap_or("") {
            "initialize" => ok(&id, json!({
                "protocolVersion": params.get("protocolVersion").cloned().unwrap_or(json!(PROTOCOL_VERSION)),
                "capabilities": { "tools": { "listChanged": true } },
                "serverInfo": { "name": SERVER, "version": thrum_core::THRUM_VERSION },
            })),
            "tools/list" => {
                let listed = self.tools.iter().filter(|tool| tool.name != ASK).map(ToolDef::listed);
                ok(&id, json!({ "tools": listed.chain(self.own_listed()).collect::<Vec<_>>() }))
            }
            "tools/call" => return self.reaches(request_id, id, &params),
            other => err(&id, -32601, format!("unknown method '{other}'")),
        };
        Asked::Answer(answered(&request_id, reply))
    }

    fn reaches(&mut self, request_id: Value, id: Value, params: &Value) -> Asked {
        let name = params.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        if name.is_empty() {
            return Asked::Answer(answered(&request_id, err(&id, -32602, "Missing tool name")));
        }
        let mut args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
        if self.serves_own(&name) {
            match name.as_str() {
                READ_RESULT => return Asked::Answer(answered(&request_id, ok(&id, self.read_result(&args)))),
                CHECK_BACKGROUND => return Asked::Answer(answered(&request_id, ok(&id, self.checked(&args)))),
                STOP_BACKGROUND => return self.stopping(&request_id, &id, &args),
                _ => {}
            }
        }
        let backgrounded = args.as_object_mut().and_then(|a| a.remove(BACKGROUND)).and_then(|b| b.as_bool()) == Some(true);
        let call_id = params
            .get("_meta")
            .and_then(|meta| meta.get("claudecode/toolUseId"))
            .and_then(Value::as_str)
            .filter(|given| !given.is_empty() && !self.reaching.contains_key(*given) && !self.background.contains_key(*given))
            .map(str::to_owned)
            .unwrap_or_else(thrum_core::rid);
        let reach = json!({ "chi": "tendril-reach", "callId": call_id, "name": name, "args": args });
        if backgrounded {
            let note = format!("Running in the background as call {call_id}. Its result comes to you as a message once it is in; carry on meanwhile, or end your turn to wait for it.");
            let started = answered(&request_id, ok(&id, json!({ "content": [{ "type": "text", "text": note }] })));
            self.background.insert(call_id, Backgrounded { name, args, output: String::new(), shown: 0 });
            return Asked::Background { started, tendril: reach };
        }
        self.reaching.insert(call_id, Reaching { request_id, id, name, args });
        Asked::Reach(reach)
    }

    pub fn grasped(&mut self, tone: &Value) -> Option<Grasped> {
        let call_id = tone.get("callId").and_then(Value::as_str)?;
        if self.forgotten.remove(call_id) {
            return Some(Grasped::Dropped);
        }
        if let Some((request_id, input)) = self.questions.remove(call_id) {
            let verdict = if tone.get("isError").and_then(Value::as_bool) == Some(true) {
                json!({ "behavior": "deny", "message": ToolResult::of(tone).words() })
            } else {
                json!({ "behavior": "allow", "updatedInput": answering(tone, &input) })
            };
            return Some(Grasped::Allowed(permitted(&request_id, verdict)));
        }
        let mut grasped = ToolResult::uncut(tone);
        let cut = grasped.fit(Some(call_id));
        self.keeps(cut);
        let info = |name: &str, args: Value| json!({
            "chi": "tendril-info",
            "callId": call_id,
            "name": name,
            "args": args,
            "result": grasped.words(),
            "isError": grasped.is_error,
        });
        if let Some(Backgrounded { name, args, .. }) = self.background.remove(call_id) {
            return Some(Grasped::Delivered(delivered(call_id, &name, &grasped), info(&name, args)));
        }
        let reaching = self.reaching.remove(call_id)?;
        let answer = answered(&reaching.request_id, ok(&reaching.id, grasped.for_claude()));
        Some(Grasped::Answer(answer, info(&reaching.name, reaching.args)))
    }

    pub fn gave_up(&mut self, call_id: &str) -> Option<String> {
        let reaching = self.reaching.remove(call_id)?;
        let never = err(&reaching.id, -32000, format!("tendril-result for callId {call_id} never came"));
        Some(answered(&reaching.request_id, never))
    }
}

fn ok(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn err(id: &Value, code: i32, message: impl Into<String>) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message.into() } })
}

fn answered(request_id: &Value, reply: Value) -> String {
    json!({
        "type": "control_response",
        "response": { "subtype": "success", "request_id": request_id, "response": { "mcp_response": reply } },
    })
    .to_string()
}

fn refused(request_id: &Value, why: &str) -> String {
    json!({ "type": "control_response", "response": { "subtype": "error", "request_id": request_id, "error": why } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(n: u64, message: Value) -> Value {
        json!({ "type": "control_request", "request_id": format!("r{n}"),
            "request": { "subtype": "mcp_message", "server_name": SERVER, "message": message } })
    }

    fn answer(asked: Asked) -> Value {
        match asked {
            Asked::Answer(line) => serde_json::from_str(&line).unwrap(),
            Asked::Reach(tone) | Asked::Ask(tone) | Asked::Background { tendril: tone, .. } | Asked::Stop { cancel: tone, .. } => panic!("it reached: {tone}"),
        }
    }

    fn reach_of(asked: Asked) -> Value {
        match asked {
            Asked::Reach(tone) => tone,
            Asked::Background { tendril, .. } | Asked::Ask(tendril) | Asked::Stop { cancel: tendril, .. } => panic!("it went elsewhere: {tendril}"),
            Asked::Answer(line) => panic!("it answered: {line}"),
        }
    }

    fn bash() -> Reach {
        Reach::offering(ToolDef::all_in(&[json!({ "name": "bash", "inputSchema": { "type": "object" } })]))
    }

    #[test]
    fn claude_is_introduced_to_the_cells_tools() {
        let introduced: Value = serde_json::from_str(&Reach::introduced()).unwrap();
        assert_eq!(introduced["type"], "control_request");
        assert_eq!(introduced["request"]["subtype"], "initialize");
        assert_eq!(introduced["request"]["sdkMcpServers"], json!([SERVER]));
    }

    #[test]
    fn claude_is_answered_its_handshake_and_listed_the_blooms_tools() {
        let mut reach = bash();
        let hi = answer(reach.asked(&asked(1, json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-11-25" } }))));
        assert_eq!(hi["response"]["request_id"], "r1");
        assert_eq!(hi["response"]["response"]["mcp_response"]["result"]["protocolVersion"], "2025-11-25");
        assert_eq!(hi["response"]["response"]["mcp_response"]["result"]["capabilities"]["tools"]["listChanged"], true);
        let noted = answer(reach.asked(&asked(2, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))));
        assert_eq!(noted["response"]["response"]["mcp_response"]["result"], json!({}));
        let listed = answer(reach.asked(&asked(3, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))));
        let tools = &listed["response"]["response"]["mcp_response"]["result"]["tools"];
        assert_eq!(tools[0]["name"], "bash");
        let own: Vec<&str> = tools.as_array().unwrap()[1..].iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(own, [READ_RESULT, CHECK_BACKGROUND, STOP_BACKGROUND], "and the cell's own tools");
    }

    #[test]
    fn a_call_reaches_on_the_hum_and_its_grasp_answers_claude() {
        let mut reach = bash();
        let call = json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "bash", "arguments": { "command": "ls" } } });
        let tendril = reach_of(reach.asked(&asked(5, call)));
        assert_eq!(tendril["chi"], "tendril-reach");
        assert_eq!(tendril["name"], "bash");
        assert_eq!(tendril["args"]["command"], "ls");
        let call_id = tendril["callId"].as_str().unwrap().to_string();
        let Some(Grasped::Answer(line, info)) = reach.grasped(&json!({ "chi": "tendril-result", "callId": call_id, "output": "boom", "isError": true })) else { panic!("answered") };
        let answered: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(answered["response"]["request_id"], "r5");
        let reply = &answered["response"]["response"]["mcp_response"];
        assert_eq!(reply["id"], 4);
        assert_eq!(reply["result"]["content"][0]["text"], "boom");
        assert_eq!(reply["result"]["isError"], true);
        assert_eq!(info["chi"], "tendril-info");
        assert_eq!(info["isError"], true);
        assert!(reach.grasped(&json!({ "chi": "tendril-result", "callId": call_id, "output": "again" })).is_none(), "a call takes one answer");
    }

    #[test]
    fn a_call_keeps_claudes_own_id() {
        let mut reach = bash();
        let call = json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call",
            "params": { "name": "bash", "arguments": {}, "_meta": { "claudecode/toolUseId": "toolu_01AB" } } });
        assert_eq!(reach_of(reach.asked(&asked(7, call)))["callId"], "toolu_01AB");
    }

    #[test]
    fn a_call_no_grasp_answers_is_given_up() {
        let mut reach = bash();
        let call = json!({ "jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": { "name": "bash", "arguments": {} } });
        let call_id = reach_of(reach.asked(&asked(9, call)))["callId"].as_str().unwrap().to_string();
        let given_up: Value = serde_json::from_str(&reach.gave_up(&call_id).unwrap()).unwrap();
        assert_eq!(given_up["response"]["response"]["mcp_response"]["error"]["code"], -32000);
        assert!(reach.gave_up(&call_id).is_none());
    }

    #[test]
    fn what_is_not_its_own_is_refused() {
        let mut reach = bash();
        let other = json!({ "type": "control_request", "request_id": "r10", "request": { "subtype": "hook_callback", "callback_id": "h1" } });
        let refused = answer(reach.asked(&other));
        assert_eq!(refused["response"]["subtype"], "error");
        assert_eq!(refused["response"]["request_id"], "r10");
    }

    #[test]
    fn a_tool_the_conversation_reached_for_before_is_offered_still() {
        let tools = ToolDef::of_tone(&json!({
            "tools": [{ "name": "bash", "inputSchema": { "type": "object" } }],
            "graft": [{ "grew": [
                { "kind": "tendril", "callId": "c1", "name": "check", "args": {} },
                { "kind": "grasp", "callId": "c1", "result": "done" },
                { "kind": "tendril", "callId": "c2", "name": "bash", "args": {} },
            ] }],
        }));
        let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, ["bash", "check"], "claude keeps a past call only to a tool its server still lists");
    }

    #[test]
    fn a_tool_is_read_as_its_cell_can_take_it() {
        let tools = ToolDef::of_tone(&json!({ "tools": [
            { "name": "a", "inputSchema": { "type": "object" } },
            { "name": "b", "parameters": { "type": "object", "properties": { "x": {} } } },
            { "name": "c", "inputSchema": null },
            { "description": "no name" },
        ] }));
        assert_eq!(tools.len(), 3);
        assert_eq!(tools[1].input_schema["properties"]["x"], json!({}));
        assert_eq!(tools[2].input_schema["type"], "object");
    }

    #[test]
    fn a_result_is_its_output() {
        assert_eq!(ToolResult::of(&json!({ "output": "hi" })).words(), "hi");
        assert_eq!(ToolResult::of(&json!({ "result": "via result" })).words(), "via result");
        assert_eq!(ToolResult::of(&json!({ "result": { "n": 2 } })).words(), r#"{"n":2}"#, "a result of any other shape is its JSON");
        assert_eq!(ToolResult::of(&json!({})).for_claude()["content"][0]["text"], "(no output)");
    }

    #[test]
    fn a_result_of_petals_reaches_claude_with_its_images() {
        let grasped = ToolResult::of(&json!({ "output": "ignored", "result": [
            { "kind": "text", "text": "a red square" },
            { "kind": "pollen", "grain": { "kind": "image", "mediaType": "image/png", "data": "AAAA" } },
            { "kind": "pollen", "grain": { "kind": "image", "mediaType": "image/png", "url": "https://x/y.png" } },
        ] }));
        let content = &grasped.for_claude()["content"];
        assert_eq!(content[0], json!({ "type": "text", "text": "a red square" }));
        assert_eq!(content[1], json!({ "type": "image", "data": "AAAA", "mimeType": "image/png" }));
        assert!(content[2]["text"].as_str().unwrap().contains("https://x/y.png"));
        assert_eq!(grasped.words(), "a red square");
        let not_petals = ToolResult::of(&json!({ "result": [{ "kind": "tendril", "name": "bash" }] }));
        assert!(not_petals.words().contains("tendril"), "only words and pollen are a result's petals");
    }

    #[test]
    fn a_result_too_long_for_claude_keeps_its_ends_and_says_what_was_cut() {
        let long: String = (0..WORDS_MOST + 500).map(|i| if i == 0 { 'A' } else { 'x' }).chain(['Z']).collect();
        let words = ToolResult::of(&json!({ "output": long })).words();
        assert!(words.starts_with('A') && words.ends_with('Z'));
        assert!(words.contains(&format!("\n[… {} chars cut: lines 1–1 of 1 …]\n", long.len() - (WORDS_MOST - 240))));
        assert!(escaped_len(&words) <= WORDS_MOST);
        let two = ToolResult::of(&json!({ "result": [{ "kind": "text", "text": long }, { "kind": "text", "text": long }] }));
        assert!(escaped_len(&two.words()) <= WORDS_MOST, "every text shares the room");
    }

    #[test]
    fn a_result_is_measured_as_claude_measures_it_escaped() {
        let quoted = "\"é\n".repeat(WORDS_MOST / 4);
        assert!(quoted.chars().count() < WORDS_MOST && escaped_len(&quoted) > WORDS_MOST);
        let words = ToolResult::of(&json!({ "output": quoted })).words();
        assert!(words.contains("chars cut"));
        assert!(escaped_len(&words) <= WORDS_MOST);
        assert_eq!(escaped_len(&words), serde_json::to_string(&words).unwrap().len() - 2);
        assert_eq!(cut("short", 10, None), "short");
    }

    #[test]
    fn claude_is_told_when_the_tools_change() {
        let mut reach = bash();
        assert!(!reach.offers(ToolDef::all_in(&[json!({ "name": "bash", "inputSchema": { "type": "object" } })])));
        assert!(reach.offers(ToolDef::all_in(&[json!({ "name": "scent" })])));
        let relisted: Value = serde_json::from_str(&Reach::relisted()).unwrap();
        assert_eq!(relisted["type"], "control_request");
        assert_eq!(relisted["request"]["subtype"], "mcp_message");
        assert_eq!(relisted["request"]["server_name"], SERVER);
        assert_eq!(relisted["request"]["message"]["method"], "notifications/tools/list_changed");
        assert!(relisted["request"]["message"].get("id").is_none(), "a notification takes no answer");
    }

    #[test]
    fn every_tool_is_offered_with_a_way_to_run_in_the_background() {
        let mut reach = bash();
        let listed = answer(reach.asked(&asked(1, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))));
        let schema = &listed["response"]["response"]["mcp_response"]["result"]["tools"][0]["inputSchema"];
        assert_eq!(schema["properties"][BACKGROUND]["type"], "boolean");
    }

    #[test]
    fn a_call_run_in_the_background_is_answered_at_once_and_its_result_delivered_as_a_message() {
        let mut reach = bash();
        let call = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "bash", "arguments": { "command": "make", BACKGROUND: true }, "_meta": { "claudecode/toolUseId": "toolu_bg" } } });
        let Asked::Background { started, tendril } = reach.asked(&asked(4, call)) else { panic!("backgrounded") };
        let started: Value = serde_json::from_str(&started).unwrap();
        assert_eq!(started["response"]["request_id"], "r4");
        assert!(started["response"]["response"]["mcp_response"]["result"]["content"][0]["text"].as_str().unwrap().contains("toolu_bg"));
        assert_eq!(tendril["args"], json!({ "command": "make" }), "the flag is the cell's, not the tool's");
        let Some(Grasped::Delivered(message, info)) = reach.grasped(&json!({ "chi": "tendril-result", "callId": "toolu_bg", "output": "built" })) else { panic!("delivered") };
        let message: Value = serde_json::from_str(&message).unwrap();
        assert_eq!(message["type"], "user");
        assert!(message["message"]["content"][0]["text"].as_str().unwrap().starts_with(BACKGROUND_DONE));
        assert_eq!(message["message"]["content"][1]["text"], "built");
        assert_eq!(info["args"], json!({ "command": "make" }));
    }

    #[test]
    fn calls_a_cancel_forgot_are_dropped_when_their_results_come() {
        let mut reach = bash();
        let backgrounded = json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "bash", "arguments": { BACKGROUND: true }, "_meta": { "claudecode/toolUseId": "toolu_x" } } });
        let Asked::Background { .. } = reach.asked(&asked(6, backgrounded)) else { panic!("backgrounded") };
        let waited = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "bash", "arguments": {}, "_meta": { "claudecode/toolUseId": "toolu_y" } } });
        reach_of(reach.asked(&asked(8, waited)));
        reach.forgets_calls();
        for call_id in ["toolu_x", "toolu_y"] {
            assert!(matches!(reach.grasped(&json!({ "chi": "tendril-result", "callId": call_id, "output": "late" })), Some(Grasped::Dropped)));
            assert!(reach.grasped(&json!({ "chi": "tendril-result", "callId": call_id, "output": "again" })).is_none());
        }
        assert!(reach.gave_up("toolu_y").is_none(), "a forgotten call is not given up on either");
    }

    #[test]
    fn a_cut_result_is_kept_and_read_a_page_at_a_time() {
        let mut reach = bash();
        let call = json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": { "name": "bash", "arguments": {}, "_meta": { "claudecode/toolUseId": "toolu_log" } } });
        reach_of(reach.asked(&asked(10, call)));
        let log: String = (1..=4000).map(|i| format!("line {i:05} {}\n", "x".repeat(60))).collect();
        let Some(Grasped::Answer(line, _)) = reach.grasped(&json!({ "chi": "tendril-result", "callId": "toolu_log", "output": log })) else { panic!("answered") };
        let answered: Value = serde_json::from_str(&line).unwrap();
        let words = answered["response"]["response"]["mcp_response"]["result"]["content"][0]["text"].as_str().unwrap().to_owned();
        assert!(words.contains("read_result with callId \"toolu_log\" and offset"), "the cut says how to read on");
        let offset: usize = words.split("and offset ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        let read = |reach: &mut Reach, offset: usize| -> String {
            let call = json!({ "jsonrpc": "2.0", "id": 11, "method": "tools/call", "params": { "name": READ_RESULT, "arguments": { "callId": "toolu_log", "offset": offset } } });
            answer(reach.asked(&asked(12, call)))["response"]["response"]["mcp_response"]["result"]["content"][0]["text"].as_str().unwrap().to_owned()
        };
        let page = read(&mut reach, offset);
        assert!(page.starts_with(&format!("line {offset:05}")));
        assert!(escaped_len(&page) <= WORDS_MOST);
        assert!(page.contains("reads on"));
        let last = read(&mut reach, 3999);
        assert!(last.contains("line 04000") && last.ends_with("of 4000; the last]"));
        let missing = answer(reach.asked(&asked(13, json!({ "jsonrpc": "2.0", "id": 14, "method": "tools/call", "params": { "name": READ_RESULT, "arguments": { "callId": "nope", "offset": 1 } } }))));
        assert_eq!(missing["response"]["response"]["mcp_response"]["result"]["isError"], true);
    }

    #[test]
    fn a_bloom_s_own_read_result_comes_before_the_cell_s() {
        let mut reach = Reach::offering(ToolDef::all_in(&[json!({ "name": READ_RESULT })]));
        let listed = answer(reach.asked(&asked(1, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))));
        let names: Vec<&str> = listed["response"]["response"]["mcp_response"]["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(names.iter().filter(|n| **n == READ_RESULT).count(), 1);
        let call = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": READ_RESULT, "arguments": {} } });
        reach_of(reach.asked(&asked(3, call)));
    }

    fn asks() -> Reach {
        Reach::offering(ToolDef::all_in(&[json!({ "name": "bash" }), json!({ "name": ASK })]))
    }

    fn permission(n: u64, tool: &str) -> Value {
        json!({ "type": "control_request", "request_id": format!("p{n}"), "request": {
            "subtype": "can_use_tool", "tool_name": tool, "tool_use_id": format!("toolu_q{n}"),
            "input": { "questions": [{ "question": "Tea or coffee?", "header": "Drink", "options": [{ "label": "Tea" }, { "label": "Coffee" }], "multiSelect": false }] },
        } })
    }

    fn verdict(grasped: Option<Grasped>) -> Value {
        let Some(Grasped::Allowed(line)) = grasped else { panic!("a question is answered by its permission") };
        serde_json::from_str::<Value>(&line).unwrap()["response"]["response"].clone()
    }

    #[test]
    fn a_question_claude_asks_reaches_the_bloom_s_asker_and_its_answer_comes_back_as_claude_s_answers() {
        let mut reach = asks();
        let listed = answer(reach.asked(&asked(1, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))));
        let names: Vec<&str> = listed["response"]["response"]["mcp_response"]["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(!names.contains(&ASK), "claude asks with its own tool, not the hum's");
        let Asked::Ask(tendril) = reach.asked(&permission(1, ASK)) else { panic!("asked") };
        assert_eq!((tendril["name"].as_str(), tendril["callId"].as_str()), (Some(ASK), Some("toolu_q1")));
        assert_eq!(tendril["args"]["questions"][0]["question"], "Tea or coffee?");
        let picked = verdict(reach.grasped(&json!({ "chi": "tendril-result", "callId": "toolu_q1", "result": { "Tea or coffee?": "Coffee" } })));
        assert_eq!(picked["behavior"], "allow");
        assert_eq!(picked["updatedInput"]["answers"], json!({ "Tea or coffee?": "Coffee" }));
        assert_eq!(picked["updatedInput"]["questions"][0]["header"], "Drink");
        let Asked::Ask(_) = reach.asked(&permission(2, ASK)) else { panic!("asked") };
        let typed = verdict(reach.grasped(&json!({ "chi": "tendril-result", "callId": "toolu_q2", "output": "Tea, iced" })));
        assert_eq!(typed["updatedInput"]["answers"], json!({ "Tea or coffee?": "Tea, iced" }), "words answer the one question");
        let Asked::Ask(_) = reach.asked(&permission(3, ASK)) else { panic!("asked") };
        let refused = verdict(reach.grasped(&json!({ "chi": "tendril-result", "callId": "toolu_q3", "output": "the person left", "isError": true })));
        assert_eq!((refused["behavior"].as_str(), refused["message"].as_str()), (Some("deny"), Some("the person left")));
    }

    #[test]
    fn a_question_no_one_offers_to_answer_and_any_other_permission_are_denied_at_once() {
        for (mut reach, tool) in [(bash(), ASK), (asks(), "Bash")] {
            let denied = answer(reach.asked(&permission(4, tool)));
            assert_eq!(denied["response"]["subtype"], "success");
            assert_eq!(denied["response"]["response"]["behavior"], "deny");
        }
    }

    fn backgrounded(reach: &mut Reach, call_id: &str) {
        let call = json!({ "jsonrpc": "2.0", "id": 20, "method": "tools/call", "params": { "name": "bash", "arguments": { "command": "make", BACKGROUND: true }, "_meta": { "claudecode/toolUseId": call_id } } });
        let Asked::Background { .. } = reach.asked(&asked(21, call)) else { panic!("backgrounded") };
    }

    fn own_call(reach: &mut Reach, name: &str, call_id: &str) -> Asked {
        reach.asked(&asked(22, json!({ "jsonrpc": "2.0", "id": 23, "method": "tools/call", "params": { "name": name, "arguments": { "callId": call_id } } })))
    }

    fn said(asked: Asked) -> Value {
        answer(asked)["response"]["response"]["mcp_response"]["result"].clone()
    }

    #[test]
    fn a_backgrounded_call_s_progress_is_shown_new_since_the_last_check() {
        let mut reach = bash();
        backgrounded(&mut reach, "toolu_make");
        assert!(said(own_call(&mut reach, CHECK_BACKGROUND, "toolu_make"))["content"][0]["text"].as_str().unwrap().contains("nothing new"));
        reach.progresses(&json!({ "chi": "tendril-meta", "callId": "toolu_make", "output": "compiling a\n" }));
        reach.progresses(&json!({ "chi": "tendril-meta", "callId": "toolu_make", "output": "compiling b\n" }));
        let first = said(own_call(&mut reach, CHECK_BACKGROUND, "toolu_make"))["content"][0]["text"].as_str().unwrap().to_owned();
        assert!(first.ends_with("compiling a\ncompiling b\n"));
        reach.progresses(&json!({ "chi": "tendril-meta", "callId": "toolu_make", "output": "linking\n" }));
        let second = said(own_call(&mut reach, CHECK_BACKGROUND, "toolu_make"))["content"][0]["text"].as_str().unwrap().to_owned();
        assert!(second.ends_with("since you last checked:\nlinking\n"), "{second}");
        reach.progresses(&json!({ "chi": "tendril-meta", "callId": "toolu_other", "output": "stray" }));
        assert_eq!(said(own_call(&mut reach, CHECK_BACKGROUND, "toolu_other"))["isError"], true);
    }

    #[test]
    fn stopping_a_backgrounded_call_cancels_that_call_alone_and_its_end_comes_as_its_result() {
        let mut reach = bash();
        backgrounded(&mut reach, "toolu_long");
        let Asked::Stop { answer, cancel } = own_call(&mut reach, STOP_BACKGROUND, "toolu_long") else { panic!("stopped") };
        assert_eq!(cancel, json!({ "chi": "cancel", "callId": "toolu_long" }));
        assert!(answer.contains("toolu_long"));
        let Some(Grasped::Delivered(message, _)) = reach.grasped(&json!({ "chi": "tendril-result", "callId": "toolu_long", "output": "stopped after 3 of 9 steps", "isError": true })) else { panic!("delivered") };
        assert!(message.contains("and it failed") && message.contains("stopped after 3 of 9 steps"));
        assert_eq!(said(own_call(&mut reach, STOP_BACKGROUND, "toolu_long"))["isError"], true, "a call that ended stops no more");
    }

    #[test]
    fn a_long_progress_shows_its_latest() {
        let shown = last_of(&format!("{}END", "x".repeat(WORDS_MOST * 2)), WORDS_MOST);
        assert!(shown.starts_with("[… ") && shown.ends_with("END"));
        assert!(escaped_len(&shown) <= WORDS_MOST);
    }
}
