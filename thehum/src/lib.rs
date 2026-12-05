use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ed25519_dalek::SigningKey;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::broadcast;

pub mod canon;
pub mod read;
pub mod retention;
pub mod sign;
pub mod sustained;
pub mod writer;

pub use ed25519_dalek::{SigningKey as Key, VerifyingKey as PubKey};
pub use hum_identity::HumId;
pub use read::{Recollection, recollect};
pub use sustained::Sustained;

pub type Seq = u64;
pub type Hash32 = [u8; 32];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RetentionMode {
    #[default]
    Archive,
    Rolling,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub mode: RetentionMode,
    #[serde(default = "default_days")]
    pub days: u32,
    #[serde(default = "default_sync_each_batch")]
    pub sync_each_batch: bool,
}

fn default_days() -> u32 { 30 }
fn default_sync_each_batch() -> bool { true }

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: RetentionMode::default(),
            days: default_days(),
            sync_each_batch: default_sync_each_batch(),
        }
    }
}

#[derive(Debug)]
pub struct SustainedByAnotherHumd(pub PathBuf);

impl std::fmt::Display for SustainedByAnotherHumd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "another humd sustains the log in {}", self.0.display())
    }
}

impl std::error::Error for SustainedByAnotherHumd {}

pub struct TheHum {
    dir: PathBuf,
    humd: String,
    cfg: Config,
    writer: writer::Writer,
    live: broadcast::Sender<Sustained>,
    _held: std::fs::File,
}

impl TheHum {
    pub fn open(dir: &Path, signing_key: SigningKey, cfg: Config) -> Result<Self> {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("create thehum dir {}", dir.display()))?;
        only_its_owner_may_enter(dir)?;
        let held = hold_exclusively(dir)?;
        let humd = hum_identity::Hid::from_pubkey(
            hum_identity::HidPrefix::Humd,
            &signing_key.verifying_key().to_bytes(),
        )
        .to_hex();
        let (live, _) = broadcast::channel::<Sustained>(1024);
        let writer = writer::Writer::start(dir, signing_key, humd.clone(), cfg.sync_each_batch, live.clone())
            .context("start the writer")?;
        Ok(Self { dir: dir.to_path_buf(), humd, cfg, writer, live, _held: held })
    }

    pub fn sustain(&self, tone: &Value) {
        self.writer.sustain(tone.clone(), None);
    }

    pub fn sustain_from(&self, bee: &str, tone: &Value) {
        self.writer.sustain(tone.clone(), Some(bee.to_string()));
    }

    pub async fn sustained(&self, tone: &Value) -> Result<Seq> {
        self.writer.sustained(tone.clone(), None).await
    }

    pub async fn sustained_from(&self, bee: &str, tone: &Value) -> Result<Seq> {
        self.writer.sustained(tone.clone(), Some(bee.to_string())).await
    }

    pub async fn flush(&self) {
        self.writer.flush().await;
    }

    pub fn tail(&self) -> broadcast::Receiver<Sustained> {
        self.live.subscribe()
    }

    pub fn humd(&self) -> &str { &self.humd }
    pub fn dir(&self) -> &Path { &self.dir }
    pub fn cfg(&self) -> &Config { &self.cfg }
}

#[cfg(unix)]
fn only_its_owner_may_enter(dir: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
        .with_context(|| format!("let only its owner enter {}", dir.display()))
}

#[cfg(not(unix))]
fn only_its_owner_may_enter(_dir: &Path) -> Result<()> {
    Ok(())
}

fn hold_exclusively(dir: &Path) -> Result<std::fs::File> {
    let path = hum_paths::thehum_lock_file(dir);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("open {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err(SustainedByAnotherHumd(dir.to_path_buf()).into()),
        Err(std::fs::TryLockError::Error(e)) => Err(e).with_context(|| format!("hold {}", path.display())),
    }
}
