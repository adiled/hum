use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::Value;
use tokio::process::Command;
use tracing::trace;

use hum_nest::CurateReport;

use crate::{Settings, cell, command::build_env, session_of, transcript};

pub const LEAVING_WAIT: Duration = Duration::from_secs(15 * 60);

pub async fn compact(sid: &hum_identity::HumId, nest_home: &str) -> Result<CurateReport> {
    let session = session_of(sid);
    let held = cell::session_lock(&session);
    let _held = held.lock().await;
    let kept_model = cell::kept_model(&session);
    if !cell::let_go(&session, LEAVING_WAIT).await {
        bail!("the cell holding session {session} did not leave within {LEAVING_WAIT:?}, so it was not compacted");
    }
    let Some(path) = transcript::find_session(&session) else { return Ok(CurateReport::default()) };
    let bytes_before = transcript::bytes_since_last_compaction(&path);
    let mut cmd = Command::new(crate::claude_program()?);
    cmd.args(["-p", "--output-format", "json", "--strict-mcp-config", "--setting-sources", "user", "--tools", "", "--resume", &session]);
    if let Some(model) = kept_model.or_else(|| transcript::last_model(&path)) {
        cmd.args(["--model", &model]);
    }
    cmd.arg("/compact")
        .current_dir(nest_home)
        .envs(build_env(&Settings::read()))
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let ran = cmd.output().await.context("run claude's /compact")?;
    let answer: Value = serde_json::from_slice(&ran.stdout)
        .with_context(|| format!("read claude's answer to /compact: {}", String::from_utf8_lossy(&ran.stderr).trim()))?;
    if !ran.status.success() || answer.get("is_error").and_then(Value::as_bool) == Some(true) {
        bail!("claude's /compact failed: {}", answer.get("result").and_then(Value::as_str).unwrap_or("it gave no reason"));
    }
    let bytes_after = transcript::bytes_since_last_compaction(&path);
    trace!(%session, bytes_before, bytes_after, "nurse.curate.compacted");
    Ok(CurateReport { bytes_before, bytes_after })
}
