use std::collections::HashMap;
use std::time::Duration;

use serde_json::{Value, json};

pub const SERVER: &str = "hum";
pub const WAIT: Duration = Duration::from_millis(thrum_core::BASH_TIMEOUT_MOST_MS + 30_000);
const PROTOCOL_VERSION: &str = "2024-11-05";
const INTRODUCED: &str = "hum-introduced";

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
        ToolDef::all_in(tone.get("tools").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default())
    }

    fn listed(&self) -> Value {
        json!({ "name": self.name, "description": self.description, "inputSchema": self.input_schema })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolResult {
    pub output: String,
    pub is_error: bool,
}

impl ToolResult {
    pub fn of(tone: &Value) -> ToolResult {
        let output = tone
            .get("output")
            .or_else(|| tone.get("result"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let is_error = tone.get("isError").and_then(Value::as_bool).unwrap_or(false);
        ToolResult { output, is_error }
    }

    fn for_claude(&self) -> Value {
        let text = if self.output.is_empty() { "(no output)" } else { self.output.as_str() };
        let mut result = json!({ "content": [{ "type": "text", "text": text }] });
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
}

impl Reach {
    pub fn offering(tools: Vec<ToolDef>) -> Reach {
        Reach { tools, reaching: HashMap::new() }
    }

    pub fn introduced() -> String {
        json!({
            "type": "control_request",
            "request_id": INTRODUCED,
            "request": { "subtype": "initialize", "sdkMcpServers": [SERVER] },
        })
        .to_string()
    }

    pub fn offers(&mut self, tools: Vec<ToolDef>) {
        self.tools = tools;
    }

    pub fn asked(&mut self, event: &Value) -> Asked {
        let request_id = event.get("request_id").cloned().unwrap_or(Value::Null);
        let request = event.get("request").cloned().unwrap_or(Value::Null);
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
                "capabilities": { "tools": {} },
                "serverInfo": { "name": SERVER, "version": thrum_core::THRUM_VERSION },
            })),
            "tools/list" => ok(&id, json!({ "tools": self.tools.iter().map(ToolDef::listed).collect::<Vec<_>>() })),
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
        let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
        let call_id = params
            .get("_meta")
            .and_then(|meta| meta.get("claudecode/toolUseId"))
            .and_then(Value::as_str)
            .filter(|given| !given.is_empty() && !self.reaching.contains_key(*given))
            .map(str::to_owned)
            .unwrap_or_else(thrum_core::rid);
        let reach = json!({ "chi": "tendril-reach", "callId": call_id, "name": name, "args": args });
        self.reaching.insert(call_id, Reaching { request_id, id, name, args });
        Asked::Reach(reach)
    }

    pub fn grasped(&mut self, tone: &Value) -> Option<(String, Value)> {
        let call_id = tone.get("callId").and_then(Value::as_str)?;
        let reaching = self.reaching.remove(call_id)?;
        let grasped = ToolResult::of(tone);
        let info = json!({
            "chi": "tendril-info",
            "callId": call_id,
            "name": reaching.name,
            "args": reaching.args,
            "result": grasped.output,
            "isError": grasped.is_error,
        });
        Some((answered(&reaching.request_id, ok(&reaching.id, grasped.for_claude())), info))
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
            Asked::Reach(tone) => panic!("it reached: {tone}"),
        }
    }

    fn reach_of(asked: Asked) -> Value {
        match asked {
            Asked::Reach(tone) => tone,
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
        let noted = answer(reach.asked(&asked(2, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))));
        assert_eq!(noted["response"]["response"]["mcp_response"]["result"], json!({}));
        let listed = answer(reach.asked(&asked(3, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))));
        let tools = &listed["response"]["response"]["mcp_response"]["result"]["tools"];
        assert_eq!(tools[0]["name"], "bash");
        assert_eq!(tools.as_array().unwrap().len(), 1);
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
        let (line, info) = reach.grasped(&json!({ "chi": "tendril-result", "callId": call_id, "output": "boom", "isError": true })).unwrap();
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
        let other = json!({ "type": "control_request", "request_id": "r10", "request": { "subtype": "can_use_tool", "tool_name": "Bash" } });
        let refused = answer(reach.asked(&other));
        assert_eq!(refused["response"]["subtype"], "error");
        assert_eq!(refused["response"]["request_id"], "r10");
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
        assert_eq!(ToolResult::of(&json!({ "output": "hi" })).output, "hi");
        assert_eq!(ToolResult::of(&json!({ "result": "via result" })).output, "via result");
        assert_eq!(ToolResult::of(&json!({})).for_claude()["content"][0]["text"], "(no output)");
    }
}
