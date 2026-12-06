//! The world a beekeeper keeps its flowers in: a humd in a root of its
//! own, the keeper as the process orchd would run, a bee of another hive
//! that opens blooms, and a bee of this hive that is its cell.

#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use hum_thrum::{Bee, Event, Options};
use serde_json::{json, Value};
use thrum_core::Role;

pub const WAIT: Duration = Duration::from_secs(30);
pub const QUIET: Duration = Duration::from_millis(400);
pub const OTHER: &str = "probe";

pub struct World {
    pub root: PathBuf,
}

static WORLD: OnceLock<World> = OnceLock::new();

pub fn world() -> &'static World {
    WORLD.get_or_init(World::new)
}

impl World {
    fn new() -> World {
        let root = tempfile::Builder::new().prefix("beekeeper").tempdir().unwrap().keep();
        unsafe {
            std::env::set_var("XDG_STATE_HOME", root.join("s"));
            std::env::set_var("XDG_CONFIG_HOME", root.join("c"));
            std::env::set_var("XDG_DATA_HOME", root.join("d"));
            std::env::set_var("XDG_CACHE_HOME", root.join("k"));
            std::env::set_var("XDG_RUNTIME_DIR", root.join("r"));
            std::env::set_var("HUM_LOG_LEVEL", "warn");
            std::env::remove_var("HUM_THRUM_SOCK");
            std::env::remove_var("HUM_SOCKET");
        }
        std::fs::create_dir_all(hum_paths::hives_d_dir()).unwrap();
        std::fs::write(hum_paths::hum_json(), json!({"humd": {"metricsAddr": "none", "irohPort": 0}}).to_string()).unwrap();
        for hive in [beekeeper::HIVE, OTHER] {
            std::fs::write(hum_paths::hive_installation(hive), "# beekeeper's test\n").unwrap();
        }
        let sock = hum_paths::thrum_sock_resolved();
        let _ = std::fs::remove_file(&sock);
        std::thread::spawn(|| {
            let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
            rt.block_on(async {
                let mut cfg = humd::DaemonConfig::from_env();
                cfg.humd_key = None;
                let _ = humd::run(cfg, std::future::pending::<()>()).await;
            });
        });
        let since = Instant::now();
        while std::os::unix::net::UnixStream::connect(&sock).is_err() {
            assert!(since.elapsed() < WAIT, "humd did not bind {}", sock.display());
            std::thread::sleep(Duration::from_millis(50));
        }
        World { root }
    }
}

pub struct Keeper {
    _child: tokio::process::Child,
    pub flower: String,
    pub log: PathBuf,
}

impl Keeper {
    /// A keeper of one flower, as a bee of its own label, nestled.
    pub async fn keeping(flower: &str) -> Keeper {
        let w = world();
        let log = w.root.join(format!("keeper-{flower}.log"));
        let out = std::fs::File::create(&log).unwrap();
        let child = tokio::process::Command::new(env!("CARGO_BIN_EXE_beekeeper"))
            .args(["--as", &format!("keeper-{flower}")])
            .env("HUM_BEEKEEPER_FLOWERS", flower)
            .env("RUST_LOG", "info")
            .env("NO_COLOR", "1")
            .stdout(out.try_clone().unwrap())
            .stderr(out)
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let since = Instant::now();
        while !std::fs::read_to_string(&log).unwrap_or_default().contains("beekeeper.nestled") {
            assert!(since.elapsed() < WAIT, "the keeper did not nestle:\n{}", std::fs::read_to_string(&log).unwrap_or_default());
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        Keeper { _child: child, flower: flower.to_string(), log }
    }
}

pub struct Forager {
    bee: Bee,
}

impl Forager {
    /// A forager of `hive`: [`OTHER`] opens blooms that wait, the
    /// keeper's own hive is a cell.
    pub async fn link(hive: &str, label: &str) -> Forager {
        world();
        let bee = Bee::link(Options::new(hive, label, Role::Forager).hello(json!({"version": "1.0.0"}))).await.unwrap();
        Forager { bee }
    }

    pub fn id(&self) -> String {
        self.bee.id().to_string()
    }

    pub async fn breathed(&mut self, model: &str) {
        let since = Instant::now();
        loop {
            assert!(since.elapsed() < WAIT, "humd never breathed that a nurse grows {model}");
            let tone = self.next().await;
            if tone["chi"] == "breath" && tone["models"].as_array().is_some_and(|m| m.iter().any(|m| m["id"] == model)) {
                return;
            }
        }
    }

    pub fn send(&self, tone: Value) {
        self.bee.send(tone);
    }

    pub fn open(&self, sid: &str, flower: &str, words: &str) {
        let mut tone = json!({"chi": "prompt", "sid": sid, "modelId": flower});
        if !words.is_empty() {
            tone["content"] = json!([{"kind": "text", "text": words}]);
        }
        self.send(tone);
    }

    pub async fn next(&mut self) -> Value {
        loop {
            match tokio::time::timeout(WAIT, self.bee.next()).await.expect("a tone in time").expect("the link lives") {
                Event::Tone(tone) => return tone,
                _ => continue,
            }
        }
    }

    pub async fn bloom(&mut self, sid: &str) -> Bloom {
        let mut bloom = Bloom::default();
        loop {
            let tone = self.next().await;
            if tone["sid"] != sid {
                continue;
            }
            match tone["chi"].as_str() {
                Some("unfurl") => {
                    bloom.said.push_str(tone["text"].as_str().unwrap_or(""));
                    if !tone["ext"].is_null() {
                        bloom.ext = tone["ext"].clone();
                    }
                }
                Some("wilt") | Some("error") => {
                    bloom.end = tone;
                    return bloom;
                }
                _ => {}
            }
        }
    }

    /// Whether anything closes the bloom on `sid` within [`QUIET`].
    pub async fn still_open(&mut self, sid: &str) -> bool {
        let until = tokio::time::Instant::now() + QUIET;
        loop {
            match tokio::time::timeout_at(until, self.bee.next()).await {
                Ok(Some(Event::Tone(tone))) if tone["sid"] == sid && (tone["chi"] == "wilt" || tone["chi"] == "error") => return false,
                Ok(Some(_)) => continue,
                Ok(None) => return false,
                Err(_) => return true,
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct Bloom {
    pub said: String,
    pub ext: Value,
    pub end: Value,
}

impl Bloom {
    pub fn ended(&self) -> String {
        let end = &self.end;
        format!("{} {}", end["chi"].as_str().unwrap_or(""), end["reason"].as_str().or(end["code"].as_str()).unwrap_or(""))
    }
}
