use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use anyhow::{Context, Result};
use command_group::AsyncCommandGroup;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStderr, ChildStdin, ChildStdout, Command};
use tokio::sync::{Mutex, mpsc, oneshot, watch};
use tracing::{trace, warn};

use hum_nest::{Cell, Egg};

use crate::command::{Session, build_argv, build_env};
use crate::reach::{Asked, Grasped, Reach, ToolDef};
use crate::stream::{Grower, Turning};
use crate::{Settings, graft, grows_on_from, instructions, session_of, transcript};

const LEAVING_CHECK: Duration = Duration::from_millis(250);
const EARLIER_CELL_LEAVES: Duration = Duration::from_secs(5);

struct Kept {
    feed: mpsc::Sender<Value>,
    left: watch::Receiver<bool>,
    model: String,
}

static KEPT: LazyLock<std::sync::Mutex<HashMap<String, Kept>>> = LazyLock::new(Default::default);
static SESSIONS: LazyLock<std::sync::Mutex<HashMap<String, Arc<Mutex<()>>>>> = LazyLock::new(Default::default);

pub fn session_lock(session_id: &str) -> Arc<Mutex<()>> {
    SESSIONS.lock().unwrap_or_else(|held| held.into_inner()).entry(session_id.to_owned()).or_default().clone()
}

fn kept() -> std::sync::MutexGuard<'static, HashMap<String, Kept>> {
    KEPT.lock().unwrap_or_else(|held| held.into_inner())
}

pub fn kept_model(session_id: &str) -> Option<String> {
    kept().get(session_id).map(|k| k.model.clone())
}

pub async fn let_go(session_id: &str, within: Duration) -> bool {
    let Some((feed, mut left)) = kept().get(session_id).map(|k| (k.feed.clone(), k.left.clone())) else { return true };
    let _ = feed.send(json!({ "chi": "curate" })).await;
    tokio::time::timeout(within, left.wait_for(|gone| *gone)).await.is_ok()
}

pub fn build_place(cwd: Option<&str>) -> Option<PathBuf> {
    let path = cwd?.strip_prefix("hum:///")?;
    let place = if path.is_empty() { hum_paths::home() } else { Path::new("/").join(path) };
    place.is_dir().then_some(place)
}

pub fn refused(model: &str, code: &str, message: &str) -> Cell {
    let (feed, mut fed) = mpsc::channel::<Value>(1);
    tokio::spawn(async move { while fed.recv().await.is_some() {} });
    let (says, said) = mpsc::channel::<Value>(1);
    let _ = says.try_send(json!({ "chi": "error", "code": code, "message": message }));
    let (exit, emerged) = oneshot::channel();
    let _ = exit.send(0);
    Cell {
        model: model.to_owned(),
        open: false,
        feed,
        mmm: Arc::new(Mutex::new(said)),
        emerged,
        ephemeral: false,
        silence: Default::default(),
    }
}

async fn tells(stdin: &mut ChildStdin, line: String) -> std::io::Result<()> {
    let mut buf = line.into_bytes();
    buf.push(b'\n');
    stdin.write_all(&buf).await?;
    stdin.flush().await
}

fn gives_up_in_time(reaching: &Arc<std::sync::Mutex<Reach>>, answers: &mpsc::UnboundedSender<String>, call_id: String) {
    let reaching = reaching.clone();
    let answers = answers.clone();
    tokio::spawn(async move {
        tokio::time::sleep(crate::reach::WAIT).await;
        let given_up = reaching.lock().unwrap_or_else(|held| held.into_inner()).gave_up(&call_id);
        if let Some(answer) = given_up {
            let _ = answers.send(answer);
        }
    });
}

struct Telling {
    stdin: ChildStdin,
    fed: mpsc::Receiver<Value>,
    answered: mpsc::UnboundedReceiver<String>,
    reaching: Arc<std::sync::Mutex<Reach>>,
    informs: mpsc::WeakSender<Value>,
    told: Option<String>,
    turning: Turning,
}

impl Telling {
    async fn lines_for(&mut self, tone: Value) -> Vec<String> {
        let chi = tone.get("chi").and_then(Value::as_str).unwrap_or_default().to_owned();
        let (relisted, grasped) = {
            let mut reaching = self.reaching.lock().unwrap_or_else(|held| held.into_inner());
            let relisted = chi == "prompt" && reaching.offers(ToolDef::of_tone(&tone));
            if chi == "tendril-meta" {
                reaching.progresses(&tone);
            }
            (relisted, (chi == "tendril-result").then(|| reaching.grasped(&tone)).flatten())
        };
        match grasped {
            Some(Grasped::Answer(line, info) | Grasped::Delivered(line, info)) => {
                if let Some(informs) = self.informs.upgrade() {
                    let _ = informs.send(info).await;
                }
                return vec![line];
            }
            Some(Grasped::Allowed(line)) => return vec![line],
            Some(Grasped::Dropped) => return vec![],
            None => {}
        }
        match chi.as_str() {
            "prompt" => {
                self.turning.interrupted.store(false, Ordering::SeqCst);
                self.turning.growing.store(true, Ordering::SeqCst);
            }
            "cancel" => {
                trace!("claude.interrupted");
                self.turning.interrupted.store(true, Ordering::SeqCst);
                self.reaching.lock().unwrap_or_else(|held| held.into_inner()).forgets_calls();
                self.turning.backgrounded.store(0, Ordering::SeqCst);
            }
            _ => {}
        }
        relisted.then(Reach::relisted).into_iter().chain(crate::stream::heard(&tone, &mut self.told)).collect()
    }

    async fn tell_claude(mut self) {
        if let Err(e) = tells(&mut self.stdin, Reach::introduced()).await {
            warn!(target: "claude-cli", "stdin.write.failed: {e}");
            return;
        }
        let mut leaving = false;
        'telling: loop {
            let lines = tokio::select! {
                tone = self.fed.recv() => {
                    let Some(tone) = tone else { break };
                    if tone.get("chi").and_then(Value::as_str) == Some("curate") {
                        leaving = true;
                        continue;
                    }
                    self.lines_for(tone).await
                }
                Some(answer) = self.answered.recv() => vec![answer],
                _ = tokio::time::sleep(LEAVING_CHECK), if leaving => {
                    if self.turning.growing.load(Ordering::SeqCst) { continue }
                    break
                }
            };
            for line in lines {
                if let Err(e) = tells(&mut self.stdin, line).await {
                    warn!(target: "claude-cli", "stdin.write.failed: {e}");
                    break 'telling;
                }
            }
        }
        trace!(target: "claude-cli", leaving, "stdin.closed");
    }
}

struct Hearing {
    grower: Grower,
    reaching: Arc<std::sync::Mutex<Reach>>,
    answers: mpsc::UnboundedSender<String>,
    says: mpsc::Sender<Value>,
    turning: Turning,
}

impl Hearing {
    async fn heard(&mut self, event: Value) -> bool {
        match event.get("type").and_then(Value::as_str) {
            Some("control_request") => {
                let asked = self.reaching.lock().unwrap_or_else(|held| held.into_inner()).asked(&event);
                match asked {
                    Asked::Answer(answer) => {
                        let _ = self.answers.send(answer);
                        true
                    }
                    Asked::Reach(tendril) => {
                        let call_id = tendril.get("callId").and_then(Value::as_str).unwrap_or_default().to_owned();
                        gives_up_in_time(&self.reaching, &self.answers, call_id);
                        self.says.send(tendril).await.is_ok()
                    }
                    Asked::Ask(tendril) => self.says.send(tendril).await.is_ok(),
                    Asked::Stop { answer, cancel } => {
                        let _ = self.answers.send(answer);
                        self.says.send(cancel).await.is_ok()
                    }
                    Asked::Background { started, tendril } => {
                        self.turning.backgrounded.fetch_add(1, Ordering::SeqCst);
                        let _ = self.answers.send(started);
                        self.says.send(tendril).await.is_ok()
                    }
                }
            }
            Some("control_response") => true,
            _ => {
                for tone in self.grower.grew(event) {
                    if self.says.send(tone).await.is_err() {
                        return false;
                    }
                }
                true
            }
        }
    }

    async fn hear_claude(mut self, stdout: ChildStdout) {
        let mut lines = BufReader::new(stdout).lines();
        loop {
            match lines.next_line().await {
                Ok(Some(line)) if line.trim().is_empty() => continue,
                Ok(Some(line)) => match serde_json::from_str::<Value>(line.trim()) {
                    Ok(event) => {
                        if !self.heard(event).await {
                            return;
                        }
                    }
                    Err(e) => warn!(target: "claude-cli", "stdout.parse.failed: {e}, line={}", line.chars().take(200).collect::<String>()),
                },
                Ok(None) => break,
                Err(e) => {
                    warn!(target: "claude-cli", "stdout.read.failed: {e}");
                    break;
                }
            }
        }
        trace!(target: "claude-cli", "stdout.eof");
    }
}

async fn drain_stderr(stderr: ChildStderr) {
    let mut lines = BufReader::new(stderr).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let line = line.trim();
        if !line.is_empty() {
            trace!(target: "claude-cli", "stderr: {line}");
        }
    }
}

pub async fn raise(spec: Egg) -> Result<Cell> {
    let worded = spec.prompt.content.as_ref().is_some_and(|c| !c.is_empty()) || spec.prompt.text.as_ref().is_some_and(|t| !t.is_empty());
    if !worded && !grows_on_from(&spec.prompt) {
        return Ok(refused(&spec.model_id, "cannot-grow-on", "claude grows on only from tool results, and this graft does not end in them"));
    }
    let derived = session_of(&spec.sid);
    let settled = session_lock(&derived);
    let _settled = settled.lock().await;
    let place = build_place(spec.prompt.cwd.as_deref()).unwrap_or_else(|| PathBuf::from(&spec.cwd));
    let cwd = std::fs::canonicalize(&place).unwrap_or(place);
    let foreign = spec.prompt.resume.clone().filter(|r| !r.is_empty());
    let running = foreign.clone().unwrap_or_else(|| derived.clone());
    let earlier = kept().get(&running).map(|k| k.left.clone());
    if let Some(mut left) = earlier
        && tokio::time::timeout(EARLIER_CELL_LEAVES, left.wait_for(|gone| *gone)).await.is_err()
    {
        warn!(session = %running, "nurse.cell.earlier-still-here");
    }
    let held = transcript::find_session(&derived);
    let mut told = match (&foreign, &held) {
        (Some(foreign), _) => transcript::find_session(foreign).and_then(|path| transcript::told(&path)),
        (None, Some(path)) => transcript::told(path),
        (None, None) => None,
    };
    let path = held.clone().unwrap_or_else(|| transcript::session_path(&cwd, &derived));
    if foreign.is_none()
        && let Some(blooms) = spec.prompt.graft.as_ref().filter(|g| !g.is_empty())
    {
        if held.is_none() {
            transcript::begin(&cwd, &derived)?;
        }
        let mut prior = graft::prior_of(blooms);
        if held.is_none()
            && let Some(system) = spec.prompt.system_prompt.as_deref().filter(|s| !s.is_empty())
            && graft::tell(&mut prior, &instructions(system))
        {
            told = Some(system.to_owned());
        }
        let into = graft::Transcript { path: &path, session_id: &derived, cwd: &cwd, model: &spec.model_id };
        let grafted = graft::graft(&prior, &into)?;
        trace!(sid = %spec.sid, blooms = blooms.len(), grafted, "nurse.graft.stitched");
    }
    let session = match foreign.as_deref() {
        Some(id) => Session::Resume(id),
        None if path.exists() => Session::Resume(&derived),
        None => Session::Begin(&derived),
    };
    let settings = Settings::read();
    let cli = crate::claude_program()?;
    let mut cmd = Command::new(&cli);
    cmd.args(build_argv(&spec, session, &settings))
        .current_dir(&cwd)
        .envs(build_env(&settings))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    spec.bounds.apply_pre_exec(cmd.as_std_mut()).with_context(|| "apply resource limits")?;
    let mut child = cmd.group_spawn().with_context(|| format!("spawn {}", cli.display()))?;
    let pid = child.inner().id();
    let stdin = child.inner().stdin.take().context("missing stdin")?;
    let stdout = child.inner().stdout.take().context("missing stdout")?;
    let stderr = child.inner().stderr.take().context("missing stderr")?;

    let (feed, fed) = mpsc::channel::<Value>(64);
    let (says, said) = mpsc::channel::<Value>(256);
    let (answers, answered) = mpsc::unbounded_channel::<String>();
    let reaching = Arc::new(std::sync::Mutex::new(Reach::offering(ToolDef::of_tone(&serde_json::to_value(&spec.prompt).unwrap_or_default()))));
    let turning = Turning::default();

    let telling = Telling {
        stdin,
        fed,
        answered,
        reaching: reaching.clone(),
        informs: says.downgrade(),
        told,
        turning: turning.clone(),
    };
    let hearing = Hearing {
        grower: Grower::new(spec.prompt.trellis.is_some(), turning.clone()),
        reaching,
        answers,
        says,
        turning,
    };
    tokio::spawn(telling.tell_claude());
    tokio::spawn(hearing.hear_claude(stdout));
    tokio::spawn(drain_stderr(stderr));

    let (rx_exit, silence) = hum_nest::process::tend(child);
    let (exit, emerged) = oneshot::channel();
    let (gone, left) = watch::channel(false);
    kept().insert(running.clone(), Kept { feed: feed.clone(), left, model: spec.model_id.clone() });
    let kept_feed = feed.clone();
    tokio::spawn(async move {
        let code = rx_exit.await.unwrap_or(1);
        let mut kept = kept();
        if kept.get(&running).is_some_and(|k| k.feed.same_channel(&kept_feed)) {
            kept.remove(&running);
        }
        drop(kept);
        let _ = gone.send(true);
        let _ = exit.send(code);
    });
    trace!(target: "claude-cli", "spawned pid={:?}", pid);

    Ok(Cell {
        model: spec.model_id.clone(),
        open: false,
        feed,
        mmm: Arc::new(Mutex::new(said)),
        emerged,
        ephemeral: false,
        silence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_place_is_this_machine_s_own_only() {
        assert_eq!(build_place(Some("hum:///")), Some(hum_paths::home()));
        assert_eq!(build_place(Some("hum:///tmp")), Some(PathBuf::from("/tmp")));
        assert_eq!(build_place(Some("hum://abc123/tmp")), None, "a place another humd names is elsewhere");
        assert_eq!(build_place(Some("hum:///no/such/place/here")), None);
        assert_eq!(build_place(None), None);
    }
}
