pub mod cell;
pub mod command;
pub mod compaction;
pub mod graft;
pub mod reach;
pub mod settings;
pub mod stream;
pub mod transcript;

use anyhow::Result;
use async_trait::async_trait;
use uuid::Uuid;

use hum_nest::{Cell, CurateReport, Egg, Nurse, Propensity};

pub use command::{BUILT_INS, Session, build_argv, build_env};
pub use settings::{Settings, Thinking};

pub const HIVE: &str = "claude-cli";

pub const DEFAULT_MODELS: &[&str] = &[
    "claude-fable-5-1",
    "claude-fable-5",
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-opus-4-8",
    "claude-opus-4-7",
    "claude-opus-4-6",
    "claude-opus-4-5",
    "claude-sonnet-5-5",
    "claude-sonnet-5",
    "claude-sonnet-4-6",
    "claude-haiku-5-5",
    "claude-haiku-4-5",
    "claude-haiku-4-5-20251001",
];

pub fn advertised_models() -> Vec<String> {
    let named: Vec<String> = std::env::var("CLAUDE_MODELS")
        .unwrap_or_default()
        .split(',')
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .collect();
    if named.is_empty() { DEFAULT_MODELS.iter().map(|m| m.to_string()).collect() } else { named }
}

pub fn claude_program() -> Result<std::path::PathBuf> {
    if let Some(named) = std::env::var_os("CLAUDE_CLI_PATH").filter(|v| !v.is_empty()) {
        return Ok(named.into());
    }
    let mut dirs = hum_paths::program_dirs();
    dirs.push(hum_paths::home().join(".claude/local"));
    hum_paths::find_program_in("claude", &dirs).ok_or_else(|| {
        let looked: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
        anyhow::anyhow!("no claude program in {}; install Claude Code, or name it in CLAUDE_CLI_PATH", looked.join(":"))
    })
}

pub const SESSION_NS: Uuid = Uuid::from_bytes([
    0x68, 0x75, 0x6d, 0x2d, 0x73, 0x65, 0x73, 0x73, 0x69, 0x6f, 0x6e, 0x2d, 0x6e, 0x73, 0x00, 0x01,
]);

pub fn session_of(sid: &hum_identity::HumId) -> String {
    sid.to_uuid_v5(SESSION_NS).to_string()
}

const TOLD_AFTER: &str = "\n</system>\nThose are the instructions for this conversation, as its system prompt, in place of any given before.";

pub fn instructions(system: &str) -> String {
    format!("<system>\n{system}{TOLD_AFTER}")
}

pub fn instructed(text: &str) -> Option<&str> {
    text.strip_prefix("<system>\n")?.strip_suffix(TOLD_AFTER)
}

pub fn grows_on_from(prompt: &thrum_core::PromptBody) -> bool {
    prompt.scion.is_none() && graft::ends_in_grasps(prompt.graft.as_deref().unwrap_or_default())
}

#[derive(Default)]
pub struct ClaudeCliNurse;

#[async_trait]
impl Nurse for ClaudeCliNurse {
    fn ephemeral(&self) -> bool {
        false
    }

    fn propensity(&self) -> Propensity {
        Propensity::StatefulSession
    }

    fn grows_on(&self) -> bool {
        true
    }

    async fn curate(&self, sid: &hum_identity::HumId, nest_home: &str) -> Result<CurateReport> {
        compaction::compact(sid, nest_home).await
    }

    async fn raise(&self, spec: Egg) -> Result<Cell> {
        cell::raise(spec).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn graft_ending(last: serde_json::Value) -> Vec<thrum_core::Bloom> {
        serde_json::from_value(json!([{
            "content": [{ "kind": "text", "text": "build it" }],
            "grew": [{ "kind": "tendril", "callId": "c-1", "name": "bash", "args": {} }, last],
        }]))
        .unwrap()
    }

    #[test]
    fn claude_grows_on_only_from_tool_results() {
        let mut prompt = thrum_core::PromptBody {
            graft: Some(graft_ending(json!({ "kind": "grasp", "callId": "c-1", "result": "ok" }))),
            ..Default::default()
        };
        assert!(grows_on_from(&prompt));
        prompt.scion = Some("}".into());
        assert!(!grows_on_from(&prompt), "a scion is not met");
        prompt.scion = None;
        prompt.graft = Some(graft_ending(json!({ "kind": "text", "text": "Buil" })));
        assert!(!grows_on_from(&prompt), "words are not continued");
        assert!(ClaudeCliNurse.grows_on());
    }

    #[tokio::test]
    async fn a_prompt_it_cannot_grow_on_is_refused_without_a_claude() {
        let mut spec = Egg::new(hum_identity::HumId::mint(), "claude-haiku-4-5", "/tmp");
        spec.prompt.graft = Some(graft_ending(json!({ "kind": "text", "text": "Buil" })));
        let cell = ClaudeCliNurse.raise(spec).await.unwrap();
        let tone = cell.mmm.lock().await.recv().await.unwrap();
        assert_eq!(tone["chi"], "error");
        assert_eq!(tone["code"], "cannot-grow-on");
        assert!(cell.mmm.lock().await.recv().await.is_none(), "and nothing else");
        assert_eq!(cell.emerged.await.unwrap(), 0);
    }

    #[test]
    fn a_session_id_is_derived_from_the_sid_alone() {
        let sid = hum_identity::HumId::mint();
        assert_eq!(session_of(&sid), session_of(&sid));
        assert_eq!(sid.to_uuid_v5(SESSION_NS).get_version_num(), 5);
    }

    #[test]
    fn instructions_are_told_and_read_back() {
        assert_eq!(instructed(&instructions("be brief")), Some("be brief"));
        assert_eq!(instructed("be brief"), None);
    }
}
