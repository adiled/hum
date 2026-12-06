use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use hum_identity::HumId;
use serde_json::Value;
use tokio::sync::{mpsc, Mutex};
use tokio_util::sync::CancellationToken;

pub mod config;
pub mod mcp;
pub mod nest;
pub mod process;
pub mod serve;
pub mod suspicion;

pub use config::NestConfig;
pub use mcp::{ToolDef, ToolResult};
pub use nest::{Ground, Nest};
pub use serve::{serve_nurse, NurseAdvert};
pub use suspicion::{Classifier, NoopClassifier, RegexClassifier, Suspicion};

#[derive(Debug, Clone)]
pub struct Egg {
    pub sid: HumId,
    pub model_id: String,
    pub cwd: String,
    pub mcp_url: Option<String>,
    pub env: HashMap<String, String>,
    pub bounds: process::Bounds,
    pub prompt: thrum_core::PromptBody,
}

impl Egg {
    pub fn new(sid: HumId, model_id: impl Into<String>, cwd: impl Into<String>) -> Self {
        Self {
            sid,
            model_id: model_id.into(),
            cwd: cwd.into(),
            mcp_url: None,
            env: HashMap::new(),
            bounds: process::Bounds::default(),
            prompt: thrum_core::PromptBody::default(),
        }
    }
}

pub struct Cell {
    pub mark: Option<u32>,
    pub model: String,
    pub open: bool,
    pub feed: mpsc::Sender<Value>,
    pub mmm: Arc<Mutex<mpsc::Receiver<Value>>>,
    pub emerged: tokio::sync::oneshot::Receiver<i32>,
    pub ephemeral: bool,
    pub silence: CancellationToken,
}

impl Cell {
    pub fn still(&self) { self.silence.cancel(); }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Propensity {
    StatefulSession,
    StatelessPerCall,
    EphemeralPerCall,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CurateReport {
    pub bytes_before: u64,
    pub bytes_after: u64,
}

impl CurateReport {
    pub fn trimmed(&self) -> u64 {
        self.bytes_before.saturating_sub(self.bytes_after)
    }
}

#[async_trait]
pub trait Nurse: Send + Sync {
    fn ephemeral(&self) -> bool;
    fn propensity(&self) -> Propensity {
        if self.ephemeral() { Propensity::EphemeralPerCall } else { Propensity::StatefulSession }
    }
    async fn raise(&self, egg: Egg) -> Result<Cell>;

    fn raises(&self) -> bool {
        true
    }

    fn hears(&self, _tone: &Value, _nest: &Nest) -> bool {
        false
    }

    fn grows_on(&self) -> bool {
        false
    }

    fn call_id(&self, _call: &Value) -> Option<String> {
        None
    }

    async fn curate(&self, _sid: &HumId, _cwd: &str) -> Result<CurateReport> {
        Ok(CurateReport::default())
    }
}
