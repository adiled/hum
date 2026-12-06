//! claude-cli — the pipe-mode Nurse for claude.
//!
//! `claude -p --input-format stream-json --output-format stream-json`.
//! Takes a [`hum_nest::Egg`], builds the CLI invocation, runs the
//! subprocess, and is its cell: fed the sigil's tones and giving back the
//! tones of what claude grew, translated by [`stream`]. The nest never sees
//! claude's arguments or its events; this crate owns them.
//!
//! A cell never works the host it runs on. Of Claude Code's own tools it
//! keeps only the built-ins its hive config names, [`BUILT_INS`] unless it
//! names others; its shell is the bloom's `bash`, one of the tools its cell
//! offers it, which a builder serves wherever the bloom builds.
//!
//! A sigil's session is claude's, its id derived from the sid in
//! [`SESSION_NS`], its transcript under `~/.claude/projects`, found by the
//! nest's path with its links resolved as claude itself finds it. A cell
//! resumes the session when its transcript exists and begins it otherwise,
//! and resumes the session a prompt names in `resume` above both.
//!
//! A prompt's graft is stitched into the session's transcript before the
//! cell resumes it, so a cell that did not grow those blooms grows on as if
//! it had, and a transcript is given only what it lacks.
//!
//! claude cannot be handed words to carry on, nor a `scion` to grow
//! toward, so a prompt with no words grows on only from tool results.
//!
//! claude signed in with a subscription takes no system prompt of a
//! caller's: `--system-prompt` and `--append-system-prompt` never reach the
//! model. So a session's system prompt is told at the head of a user
//! turn, [`instructions`] wrapping it: the first, fed to a new session or
//! stitched in with its graft, and again the turn it changes in. A cell
//! raised on a session begun before reads what it was told from its
//! transcript.
//!
//! Claude Code names each call by its own tool use id, in the call's
//! `_meta`, and its cell keeps it, so a caller and claude's transcript
//! name a call alike.
//!
//! How the bloom grows reaches claude where its CLI can take it: a
//! `trellis` is its `--json-schema`, `"json"` being any object, and a
//! `sepal` effort its `--effort`, an effort below low taken as low. A
//! prompt's `allowedTools` are its `--allowed-tools`.

pub mod graft;
pub mod reach;
pub mod settings;
pub mod stream;

use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};
use async_trait::async_trait;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use command_group::AsyncCommandGroup;
use tokio::process::Command;
use tokio::sync::{mpsc, Mutex};
use tracing::{trace, warn};
use uuid::Uuid;

use hum_nest::{Propensity, Cell, Egg, Nurse};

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
    if named.is_empty() {
        DEFAULT_MODELS.iter().map(|m| m.to_string()).collect()
    } else {
        named
    }
}

pub fn claude_program() -> Result<std::path::PathBuf> {
    if let Some(named) = std::env::var_os("CLAUDE_CLI_PATH").filter(|v| !v.is_empty()) {
        return Ok(named.into());
    }
    let mut dirs = hum_paths::program_dirs();
    dirs.push(hum_paths::home().join(".claude/local"));
    hum_paths::find_program_in("claude", &dirs).ok_or_else(|| {
        let looked: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
        anyhow::anyhow!(
            "no claude program in {}; install Claude Code, or name it in CLAUDE_CLI_PATH",
            looked.join(":")
        )
    })
}

pub const BUILT_INS: &[&str] = &["Agent", "TaskCreate", "TaskGet", "TaskList", "TaskUpdate", "WebSearch"];

pub const SESSION_NS: Uuid = Uuid::from_bytes([
    0x68, 0x75, 0x6d, 0x2d, 0x73, 0x65, 0x73, 0x73, 0x69, 0x6f, 0x6e, 0x2d, 0x6e, 0x73, 0x00, 0x01,
]);

fn refused(model: &str, code: &str, message: &str) -> Cell {
    let (feed, mut fed) = mpsc::channel::<Value>(1);
    tokio::spawn(async move { while fed.recv().await.is_some() {} });
    let (tx_evt, rx_evt) = mpsc::channel::<Value>(1);
    let _ = tx_evt.try_send(serde_json::json!({ "chi": "error", "code": code, "message": message }));
    let (exit, emerged) = tokio::sync::oneshot::channel();
    let _ = exit.send(0);
    Cell {
        model: model.to_owned(),
        open: false,
        feed,
        mmm: std::sync::Arc::new(Mutex::new(rx_evt)),
        emerged,
        ephemeral: false,
        silence: Default::default(),
    }
}

pub fn grows_on_from(prompt: &thrum_core::PromptBody) -> bool {
    prompt.scion.is_none() && graft::ends_in_grasps(prompt.graft.as_deref().unwrap_or(&[]))
}

pub struct ClaudeCliNurse;

impl Default for ClaudeCliNurse {
    fn default() -> Self { Self }
}

pub fn session_of(sid: &hum_identity::HumId) -> String {
    sid.to_uuid_v5(SESSION_NS).to_string()
}

pub enum Session<'a> {
    Resume(&'a str),
    Begin(&'a str),
}

pub fn build_argv(spec: &Egg, session: Session<'_>, settings: &Settings) -> Vec<String> {
    let mut argv = vec![
        "-p".to_string(),
        "--verbose".to_string(),
        "--model".to_string(), spec.model_id.clone(),
        "--dangerously-skip-permissions".to_string(),
        "--disable-slash-commands".to_string(),
        "--input-format".to_string(), "stream-json".to_string(),
        "--output-format".to_string(), "stream-json".to_string(),
        "--include-partial-messages".to_string(),
    ];
    argv.push("--strict-mcp-config".into());
    if let Some(allowed) = spec.prompt.allowed_tools.as_ref().filter(|a| !a.is_empty()) {
        argv.push("--allowed-tools".into());
        argv.push(allowed.join(" "));
    }
    argv.push("--tools".into());
    argv.push(settings.built_ins.join(","));
    if let Some(sp) = spec.prompt.system_prompt.as_deref().filter(|s| !s.is_empty()) {
        argv.push("--system-prompt".into());
        argv.push(sp.to_string());
    }
    match &spec.prompt.trellis {
        Some(schema @ Value::Object(_)) => {
            argv.push("--json-schema".into());
            argv.push(schema.to_string());
        }
        Some(Value::String(shape)) if shape == "json" => {
            argv.push("--json-schema".into());
            argv.push(r#"{"type":"object"}"#.into());
        }
        _ => {}
    }
    if let Some(effort) = spec.prompt.sepal.as_ref().and_then(|s| s.effort.as_deref()) {
        argv.push("--effort".into());
        argv.push(match effort {
            "medium" | "high" | "xhigh" | "max" => effort.to_string(),
            _ => "low".to_string(),
        });
    }
    match session {
        Session::Resume(id) => {
            argv.push("--resume".into());
            argv.push(id.to_string());
        }
        Session::Begin(id) => {
            argv.push("--session-id".into());
            argv.push(id.to_string());
        }
    }
    argv
}

const TOLD_AFTER: &str = "\n</system>\nThose are the instructions for this conversation, as its system prompt, in place of any given before.";

pub fn instructions(system: &str) -> String {
    format!("<system>\n{system}{TOLD_AFTER}")
}

pub fn instructed(text: &str) -> Option<&str> {
    text.strip_prefix("<system>\n")?.strip_suffix(TOLD_AFTER)
}

pub fn build_env(settings: &Settings) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = vec![
        ("CLAUDE_CODE_DISABLE_CLAUDE_MDS".into(), "1".into()),
        ("CLAUDE_CODE_DISABLE_AUTO_MEMORY".into(), "1".into()),
        ("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS".into(), "1".into()),
        ("CLAUDE_CODE_DISABLE_FAST_MODE".into(), "1".into()),
        ("ENABLE_TOOL_SEARCH".into(), "false".into()),
        ("MAX_MCP_OUTPUT_TOKENS".into(), reach::TOKENS_MOST.to_string()),
    ];
    if !settings.thinking.interleaved {
        env.push(("DISABLE_INTERLEAVED_THINKING".into(), "1".into()));
    }
    if !settings.thinking.adaptive {
        env.push(("CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING".into(), "1".into()));
    }
    if settings.thinking.shown {
        env.push(("CLAUDE_CODE_THINKING_DISPLAY_UPDATES".into(), "0".into()));
    }
    if let Ok(path) = std::env::var("PATH") {
        env.push(("PATH".into(), path));
    }
    env.push(("HOME".into(), hum_paths::home().to_string_lossy().into_owned()));
    env
}

async fn tells(stdin: &mut tokio::process::ChildStdin, line: String) -> std::io::Result<()> {
    let mut buf = line.into_bytes();
    buf.push(b'\n');
    stdin.write_all(&buf).await?;
    stdin.flush().await
}

fn gives_up_in_time(reaching: &Arc<std::sync::Mutex<reach::Reach>>, answers: &mpsc::UnboundedSender<String>, call_id: String) {
    let reaching = reaching.clone();
    let answers = answers.clone();
    tokio::spawn(async move {
        tokio::time::sleep(reach::WAIT).await;
        let given_up = reaching.lock().unwrap_or_else(|held| held.into_inner()).gave_up(&call_id);
        if let Some(answer) = given_up {
            let _ = answers.send(answer);
        }
    });
}

#[async_trait]
impl Nurse for ClaudeCliNurse {
    fn ephemeral(&self) -> bool { false }
    fn propensity(&self) -> Propensity { Propensity::StatefulSession }
    fn grows_on(&self) -> bool { true }

    async fn curate(&self, sid: &hum_identity::HumId, cwd: &str) -> Result<hum_nest::CurateReport> {
        let derived = session_of(sid);
        let cwd = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.into());
        let path = graft::session_path(&cwd, &derived);
        if !path.exists() {
            trace!(sid = %sid, path = %path.display(), "nurse.curate.no-transcript");
            return Ok(hum_nest::CurateReport::default());
        }

        let pruned = graft::prune_jsonl(&path)?;
        trace!(
            sid = %sid,
            trimmed = pruned.trimmed,
            stripped = pruned.stripped,
            bytes_before = pruned.bytes_before,
            bytes_after = pruned.bytes_after,
            "nurse.curate.pruned"
        );

        Ok(hum_nest::CurateReport {
            bytes_before: pruned.bytes_before as u64,
            bytes_after: pruned.bytes_after as u64,
        })
    }

    async fn raise(&self, spec: Egg) -> Result<Cell> {
        let worded = spec.prompt.content.as_ref().is_some_and(|c| !c.is_empty())
            || spec.prompt.text.as_ref().is_some_and(|t| !t.is_empty());
        if !worded && !grows_on_from(&spec.prompt) {
            return Ok(refused(&spec.model_id, "cannot-grow-on", "claude grows on only from tool results, and this graft does not end in them"));
        }
        let derived = session_of(&spec.sid);
        let cwd = std::fs::canonicalize(&spec.cwd).unwrap_or_else(|_| spec.cwd.clone().into());
        let path = graft::session_path(&cwd, &derived);
        let foreign = spec.prompt.resume.clone().filter(|r| !r.is_empty());
        let begun = foreign.is_some() || path.exists();
        let mut told = if begun { graft::told(&graft::session_path(&cwd, foreign.as_deref().unwrap_or(&derived))) } else { None };
        if foreign.is_none()
            && let Some(blooms) = spec.prompt.graft.as_ref().filter(|g| !g.is_empty())
        {
            if !path.exists() {
                graft::create_claude_session(&cwd, &derived)?;
            }
            let mut prior = graft::prior_of(blooms);
            if !begun
                && let Some(system) = spec.prompt.system_prompt.as_deref().filter(|s| !s.is_empty())
                && graft::tell(&mut prior, &instructions(system))
            {
                told = Some(system.to_owned());
            }
            let stitched = graft::graft(&prior, &path, &derived, &cwd, None)?;
            trace!(sid = %spec.sid, blooms = blooms.len(), grafted = stitched.grafted, "nurse.graft.stitched");
        }
        let session = match foreign.as_deref() {
            Some(id) => Session::Resume(id),
            None if path.exists() => Session::Resume(&derived),
            None => Session::Begin(&derived),
        };
        let settings = Settings::read();
        let cli = claude_program()?;
        let argv = build_argv(&spec, session, &settings);
        let env = build_env(&settings);
        let interrupted = Arc::new(AtomicBool::new(false));
        let mut grower = stream::Grower::new(spec.prompt.trellis.is_some(), interrupted.clone());

        let mut cmd = Command::new(&cli);
        cmd.args(&argv)
            .current_dir(&spec.cwd)
            .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        spec.bounds.apply_pre_exec(cmd.as_std_mut())
            .with_context(|| "apply resource limits")?;

        let mut child = cmd.group_spawn().with_context(|| format!("spawn {}", cli.display()))?;
        let pid = child.inner().id();
        let mut stdin = child.inner().stdin.take().context("missing stdin")?;
        let stdout = child.inner().stdout.take().context("missing stdout")?;
        let stderr = child.inner().stderr.take().context("missing stderr")?;

        let (tx_in, mut rx_in) = mpsc::channel::<Value>(64);
        let (tx_evt, rx_evt) = mpsc::channel::<Value>(256);
        let (answers, mut answered) = mpsc::unbounded_channel::<String>();
        let offered = reach::ToolDef::all_in(spec.prompt.tools.as_deref().unwrap_or_default());
        let reaching = Arc::new(std::sync::Mutex::new(reach::Reach::offering(offered)));

        let fed_reaching = reaching.clone();
        let informs = tx_evt.downgrade();
        tokio::spawn(async move {
            if let Err(e) = tells(&mut stdin, reach::Reach::introduced()).await {
                warn!(target: "claude-cli", "stdin.write.failed: {e}");
                return;
            }
            'telling: loop {
                let lines: Vec<String> = tokio::select! {
                    tone = rx_in.recv() => {
                        let Some(tone) = tone else { break };
                        let chi = tone.get("chi").and_then(Value::as_str).unwrap_or_default().to_owned();
                        let (relisted, grasped) = {
                            let mut reaching = fed_reaching.lock().unwrap_or_else(|held| held.into_inner());
                            let relisted = chi == "prompt" && reaching.offers(reach::ToolDef::of_tone(&tone));
                            (relisted, reaching.grasped(&tone))
                        };
                        match grasped {
                            Some((answer, info)) => {
                                if let Some(tells) = informs.upgrade() {
                                    let _ = tells.send(info).await;
                                }
                                vec![answer]
                            }
                            None => {
                                match chi.as_str() {
                                    "prompt" => interrupted.store(false, Ordering::SeqCst),
                                    "cancel" => interrupted.store(true, Ordering::SeqCst),
                                    _ => {}
                                }
                                relisted.then(reach::Reach::relisted).into_iter().chain(stream::heard(&tone, &mut told)).collect()
                            }
                        }
                    }
                    Some(answer) = answered.recv() => vec![answer],
                };
                for line in lines {
                    if let Err(e) = tells(&mut stdin, line).await {
                        warn!(target: "claude-cli", "stdin.write.failed: {e}");
                        break 'telling;
                    }
                }
            }
            trace!(target: "claude-cli", "stdin.closed");
        });

        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            loop {
                match reader.next_line().await {
                    Ok(Some(line)) => {
                        let line = line.trim();
                        if line.is_empty() { continue; }
                        match serde_json::from_str::<Value>(line) {
                            Ok(event) => match event.get("type").and_then(Value::as_str) {
                                Some("control_request") => {
                                    let asked = reaching.lock().unwrap_or_else(|held| held.into_inner()).asked(&event);
                                    match asked {
                                        reach::Asked::Answer(answer) => {
                                            let _ = answers.send(answer);
                                        }
                                        reach::Asked::Reach(tendril) => {
                                            let call_id = tendril.get("callId").and_then(Value::as_str).unwrap_or_default().to_owned();
                                            gives_up_in_time(&reaching, &answers, call_id);
                                            if tx_evt.send(tendril).await.is_err() { return; }
                                        }
                                    }
                                }
                                Some("control_response") => {}
                                _ => {
                                    for tone in grower.grew(event) {
                                        if tx_evt.send(tone).await.is_err() { return; }
                                    }
                                }
                            },
                            Err(e) => {
                                warn!(target: "claude-cli", "stdout.parse.failed: {e}, line={}", &line.chars().take(200).collect::<String>());
                            }
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        warn!(target: "claude-cli", "stdout.read.failed: {e}");
                        break;
                    }
                }
            }
            trace!(target: "claude-cli", "stdout.eof");
        });

        tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let line = line.trim();
                if !line.is_empty() {
                    trace!(target: "claude-cli", "stderr: {line}");
                }
            }
        });

        let (rx_exit, cancel) = hum_nest::process::tend(child);

        trace!(target: "claude-cli", "spawned pid={:?}", pid);

        Ok(Cell {
            model: spec.model_id.clone(),
            open: false,
            feed: tx_in,
            mmm: std::sync::Arc::new(Mutex::new(rx_evt)),
            emerged: rx_exit,
            ephemeral: false,
            silence: cancel,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn egg() -> Egg {
        Egg::new(hum_identity::HumId::mint(), "claude-haiku-4-5", "/tmp")
    }

    fn argv_of(spec: &Egg, session: Session<'_>) -> Vec<String> {
        build_argv(spec, session, &Settings::default())
    }

    fn set(env: &[(String, String)], key: &str) -> Option<String> {
        env.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    fn graft_ending(last: serde_json::Value) -> Vec<thrum_core::Bloom> {
        serde_json::from_value(serde_json::json!([{
            "content": [{ "kind": "text", "text": "build it" }],
            "grew": [{ "kind": "tendril", "callId": "c-1", "name": "bash", "args": {} }, last],
        }]))
        .unwrap()
    }

    #[test]
    fn claude_grows_on_only_from_tool_results() {
        let mut prompt = thrum_core::PromptBody {
            graft: Some(graft_ending(serde_json::json!({ "kind": "grasp", "callId": "c-1", "result": "ok" }))),
            ..Default::default()
        };
        assert!(grows_on_from(&prompt));
        prompt.scion = Some("}".into());
        assert!(!grows_on_from(&prompt), "a scion is not met");
        prompt.scion = None;
        prompt.graft = Some(graft_ending(serde_json::json!({ "kind": "text", "text": "Buil" })));
        assert!(!grows_on_from(&prompt), "words are not continued");
        assert!(ClaudeCliNurse.grows_on());
    }

    #[tokio::test]
    async fn a_prompt_it_cannot_grow_on_is_refused_without_a_claude() {
        let mut spec = egg();
        spec.prompt.graft = Some(graft_ending(serde_json::json!({ "kind": "text", "text": "Buil" })));
        let cell = ClaudeCliNurse.raise(spec).await.unwrap();
        let tone = cell.mmm.lock().await.recv().await.unwrap();
        assert_eq!(tone["chi"], "error");
        assert_eq!(tone["code"], "cannot-grow-on");
        assert!(cell.mmm.lock().await.recv().await.is_none(), "and nothing else");
        assert_eq!(cell.emerged.await.unwrap(), 0);
    }

    #[test]
    fn argv_includes_basics() {
        let argv = argv_of(&egg(), Session::Begin("s"));
        assert!(argv.contains(&"-p".to_string()));
        assert!(argv.contains(&"--verbose".to_string()));
        assert!(argv.contains(&"claude-haiku-4-5".to_string()));
        assert!(argv.contains(&"--dangerously-skip-permissions".to_string()));
        assert!(argv.iter().any(|a| a == "stream-json"));
    }

    #[test]
    fn argv_names_the_built_ins_a_cell_keeps_and_no_others() {
        let argv = argv_of(&egg(), Session::Begin("s"));
        let i = argv.iter().position(|a| a == "--tools").expect("the built-ins are named");
        assert_eq!(argv[i + 1], BUILT_INS.join(","));
        assert!(!argv.iter().any(|a| a == "--disallowed-tools"));
        let none = build_argv(&egg(), Session::Begin("s"), &Settings { built_ins: vec![], ..Settings::default() });
        let i = none.iter().position(|a| a == "--tools").unwrap();
        assert_eq!(none[i + 1], "", "an empty list keeps none");
    }

    #[test]
    fn argv_keeps_the_hosts_own_servers_out() {
        let argv = argv_of(&egg(), Session::Begin("s"));
        assert!(argv.iter().any(|a| a == "--strict-mcp-config"));
        assert!(!argv.iter().any(|a| a == "--mcp-config"), "its tools come from its cell alone");
    }

    #[test]
    fn argv_takes_the_prompts_system_prompt_and_allowed_tools() {
        let mut spec = egg();
        spec.prompt.system_prompt = Some("Be terse.".into());
        spec.prompt.allowed_tools = Some(vec!["mcp__hum__bash".into()]);
        let argv = argv_of(&spec, Session::Begin("s"));
        let i = argv.iter().position(|a| a == "--system-prompt").unwrap();
        assert_eq!(argv[i + 1], "Be terse.");
        let a = argv.iter().position(|a| a == "--allowed-tools").unwrap();
        assert_eq!(argv[a + 1], "mcp__hum__bash");
    }

    #[test]
    fn a_trellis_and_an_effort_reach_the_cli() {
        let mut spec = egg();
        spec.prompt.trellis = Some(serde_json::json!("json"));
        spec.prompt.sepal = Some(thrum_core::Sepal { effort: Some("minimal".into()), budget: None });
        let argv = argv_of(&spec, Session::Begin("s"));
        let i = argv.iter().position(|a| a == "--json-schema").expect("a trellis is a schema");
        assert_eq!(argv[i + 1], r#"{"type":"object"}"#);
        let e = argv.iter().position(|a| a == "--effort").expect("an effort");
        assert_eq!(argv[e + 1], "low");
    }

    #[test]
    fn a_session_is_resumed_or_begun() {
        let argv = argv_of(&egg(), Session::Resume("abc-123"));
        let i = argv.iter().position(|a| a == "--resume").unwrap();
        assert_eq!(argv[i + 1], "abc-123");
        let argv = argv_of(&egg(), Session::Begin("def-456"));
        let i = argv.iter().position(|a| a == "--session-id").unwrap();
        assert_eq!(argv[i + 1], "def-456");
    }

    #[test]
    fn a_session_id_is_derived_from_the_sid_alone() {
        let sid = hum_identity::HumId::mint();
        assert_eq!(session_of(&sid), session_of(&sid));
        assert_eq!(sid.to_uuid_v5(SESSION_NS).get_version_num(), 5);
    }

    #[test]
    fn env_turns_off_what_a_cell_must_not_do() {
        let env = build_env(&Settings::default());
        assert_eq!(set(&env, "ENABLE_TOOL_SEARCH").as_deref(), Some("false"));
        assert_eq!(set(&env, "MAX_MCP_OUTPUT_TOKENS"), Some(reach::TOKENS_MOST.to_string()));
    }

    #[test]
    fn thinking_is_as_the_hive_config_says() {
        let env = build_env(&Settings::default());
        assert_eq!(set(&env, "DISABLE_INTERLEAVED_THINKING").as_deref(), Some("1"));
        assert_eq!(set(&env, "CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING").as_deref(), Some("1"));
        assert_eq!(set(&env, "CLAUDE_CODE_THINKING_DISPLAY_UPDATES").as_deref(), Some("0"), "its words are shown");
        let thinking = Thinking { interleaved: true, adaptive: true, shown: false };
        let env = build_env(&Settings { thinking, ..Settings::default() });
        for key in ["DISABLE_INTERLEAVED_THINKING", "CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING", "CLAUDE_CODE_THINKING_DISPLAY_UPDATES"] {
            assert_eq!(set(&env, key), None, "{key} is left to claude");
        }
    }
}
