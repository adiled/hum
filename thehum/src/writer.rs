use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use anyhow::{Context, Result, anyhow};
use chrono::{DateTime, Utc};
use ed25519_dalek::SigningKey;
use parking_lot::Mutex;
use serde_json::Value;
use tokio::sync::{broadcast, oneshot};

use crate::{Event, Hash32, HumId, Seq, canon, read, sign};

const MOST_IN_A_BATCH: usize = 1024;

enum Order {
    Keep { tone: Value, bee: Option<String>, told: Option<oneshot::Sender<Result<Seq>>> },
    Flush(oneshot::Sender<()>),
}

pub(crate) struct Writer {
    orders: Mutex<Option<mpsc::Sender<Order>>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Writer {
    pub(crate) fn start(
        dir: &Path,
        key: SigningKey,
        author: String,
        sync_each_batch: bool,
        live: broadcast::Sender<Event>,
    ) -> Result<Self> {
        let tip = Tip::of_the_newest_event_on_disk(dir)?;
        let (orders, handed) = mpsc::channel();
        let mut appender = SoleAppender {
            dir: dir.to_path_buf(),
            key,
            author,
            sync_each_batch,
            live,
            tip,
            sealed: BTreeSet::new(),
        };
        let thread = std::thread::Builder::new()
            .name("thehum-writer".into())
            .spawn(move || appender.append_until_closed(handed))
            .context("spawn the writer")?;
        Ok(Self { orders: Mutex::new(Some(orders)), thread: Mutex::new(Some(thread)) })
    }

    pub(crate) fn keep(&self, tone: Value, bee: Option<String>) {
        self.order(Order::Keep { tone, bee, told: None });
    }

    pub(crate) async fn kept(&self, tone: Value, bee: Option<String>) -> Result<Seq> {
        let (tx, rx) = oneshot::channel();
        self.order(Order::Keep { tone, bee, told: Some(tx) });
        rx.await.map_err(|_| anyhow!("the writer stopped before keeping it"))?
    }

    pub(crate) async fn flush(&self) {
        let (tx, rx) = oneshot::channel();
        self.order(Order::Flush(tx));
        let _ = rx.await;
    }

    fn order(&self, order: Order) {
        let stopped = match self.orders.lock().as_ref() {
            Some(orders) => orders.send(order).is_err(),
            None => true,
        };
        if stopped {
            tracing::warn!(target: "thehum", "writer.stopped — a tone was handed to a writer that no longer writes");
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.orders.lock().take();
        if let Some(thread) = self.thread.lock().take() {
            let _ = thread.join();
        }
    }
}

#[derive(Clone, Copy)]
struct Tip {
    seq: Seq,
    hash: Hash32,
}

impl Tip {
    fn of_the_newest_event_on_disk(dir: &Path) -> Result<Self> {
        for path in read::day_files(dir)?.iter().rev() {
            let held = read::read_day_file(path);
            let last = held
                .events
                .iter()
                .enumerate()
                .max_by_key(|(at, e)| (e.seq, *at))
                .map(|(_, e)| e);
            if let Some(last) = last {
                return Ok(Self { seq: last.seq, hash: last.hash() });
            }
        }
        Ok(Self { seq: 0, hash: [0u8; 32] })
    }

    fn sign_the_next(&mut self, tone: Value, bee: Option<String>, key: &SigningKey, author: &str) -> Event {
        let text = |k: &str| tone.get(k).and_then(Value::as_str).map(str::to_string);
        let id = |s: String| HumId::parse(&s).unwrap_or_else(|_| HumId::from_foreign(&s));
        self.seq += 1;
        let mut event = Event {
            chi: text("chi").unwrap_or_default(),
            sid: text("sid").map(id),
            rid: text("rid").map(id).unwrap_or_else(HumId::mint),
            body: tone,
            bee,
            author: author.to_string(),
            seq: self.seq,
            ts_ms: Utc::now().timestamp_millis(),
            prev_hash: hex::encode(self.hash),
            sig: String::new(),
        };
        let canonical = canon::canonical_bytes_of(&event);
        event.sig = sign::sign_canonical(key, &canonical);
        self.hash = sign::hash256(&canonical);
        event
    }
}

struct SoleAppender {
    dir: PathBuf,
    key: SigningKey,
    author: String,
    sync_each_batch: bool,
    live: broadcast::Sender<Event>,
    tip: Tip,
    sealed: BTreeSet<PathBuf>,
}

impl SoleAppender {
    fn append_until_closed(&mut self, handed: mpsc::Receiver<Order>) {
        while let Ok(first) = handed.recv() {
            let mut batch = vec![first];
            while batch.len() < MOST_IN_A_BATCH {
                match handed.try_recv() {
                    Ok(more) => batch.push(more),
                    Err(_) => break,
                }
            }
            self.append_batch_or_leave_the_tip(batch);
        }
    }

    fn append_batch_or_leave_the_tip(&mut self, batch: Vec<Order>) {
        let before = self.tip;
        let mut events = Vec::new();
        let mut flushed = Vec::new();
        for order in batch {
            match order {
                Order::Keep { tone, bee, told } => {
                    events.push((self.tip.sign_the_next(tone, bee, &self.key, &self.author), told));
                }
                Order::Flush(told) => flushed.push(told),
            }
        }
        let written = self.write_whole_lines_then_sync(events.iter().map(|(e, _)| e));
        if let Err(e) = &written {
            self.tip = before;
            tracing::warn!(target: "thehum", err = %e, lost = events.len(), "writer.write.failed — the batch was not kept");
        }
        for (event, told) in events {
            if let Some(told) = told {
                let _ = told.send(match &written {
                    Ok(()) => Ok(event.seq),
                    Err(e) => Err(anyhow!("not kept: {e}")),
                });
            }
            if written.is_ok() {
                let _ = self.live.send(event);
            }
        }
        for told in flushed {
            let _ = told.send(());
        }
    }

    fn write_whole_lines_then_sync<'a>(&mut self, events: impl Iterator<Item = &'a Event>) -> Result<()> {
        let mut by_day: BTreeMap<PathBuf, Vec<u8>> = BTreeMap::new();
        for event in events {
            let mut line = serde_json::to_vec(event).context("serialize event")?;
            line.push(b'\n');
            by_day.entry(day_file(&self.dir, event.ts_ms)).or_default().extend(line);
        }
        for (path, lines) in by_day {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .read(true)
                .open(&path)
                .with_context(|| format!("open {}", path.display()))?;
            if !self.sealed.contains(&path) {
                seal_torn_tail(&mut file).with_context(|| format!("seal {}", path.display()))?;
                self.sealed.insert(path.clone());
            }
            file.write_all(&lines).with_context(|| format!("write {}", path.display()))?;
            if self.sync_each_batch {
                file.sync_data().with_context(|| format!("sync {}", path.display()))?;
            }
        }
        Ok(())
    }
}

fn seal_torn_tail(file: &mut std::fs::File) -> std::io::Result<()> {
    let len = file.metadata()?.len();
    if len == 0 {
        return Ok(());
    }
    let mut last = [0u8; 1];
    file.seek(SeekFrom::Start(len - 1))?;
    file.read_exact(&mut last)?;
    if last[0] != b'\n' {
        file.write_all(b"\n")?;
    }
    Ok(())
}

pub(crate) fn day_file(dir: &Path, ts_ms: i64) -> PathBuf {
    let day = DateTime::<Utc>::from_timestamp_millis(ts_ms)
        .unwrap_or(DateTime::<Utc>::UNIX_EPOCH)
        .format("%Y-%m-%d");
    dir.join(format!("{day}.{}", hum_paths::THEHUM_NDJSON_EXT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, TheHum};
    use rand::rngs::OsRng;
    use serde_json::json;
    use std::collections::HashMap;
    use tempfile::TempDir;

    fn tone(chi: &str, n: u64) -> Value {
        json!({"chi": chi, "rid": HumId::mint().to_string(), "n": n})
    }

    fn whole(dir: &Path, t: &TheHum, key: &SigningKey) -> bool {
        let keys = HashMap::from([(t.author().to_string(), key.verifying_key())]);
        crate::recollect(&read::read_all_held(dir).unwrap(), &keys).chains[t.author()].is_whole()
    }

    #[tokio::test]
    async fn each_kept_tone_takes_the_next_seq() {
        let tmp = TempDir::new().unwrap();
        let t = TheHum::open(tmp.path(), SigningKey::generate(&mut OsRng), Config::default()).unwrap();
        let seqs = [
            t.kept(&tone("prompt", 1)).await.unwrap(),
            t.kept(&tone("unfurl", 2)).await.unwrap(),
            t.kept(&tone("wilt", 3)).await.unwrap(),
        ];
        assert_eq!(seqs, [1, 2, 3]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 8)]
    async fn tones_handed_in_at_once_from_many_tasks_never_fork_the_chain() {
        let tmp = TempDir::new().unwrap();
        let key = SigningKey::generate(&mut OsRng);
        let t = std::sync::Arc::new(TheHum::open(tmp.path(), key.clone(), Config::default()).unwrap());
        let mut tasks = Vec::new();
        for task in 0..32u64 {
            let t = t.clone();
            tasks.push(tokio::spawn(async move {
                for n in 0..25u64 {
                    t.keep_from("bee_many", &tone("hello", task * 100 + n));
                }
            }));
        }
        for task in tasks {
            task.await.unwrap();
        }
        t.flush().await;
        let held = read::read_all_held(tmp.path()).unwrap();
        assert_eq!(held.events.len(), 800);
        assert!(held.unreadable.is_empty(), "every line is whole: {:?}", held.unreadable);
        assert!(held.events.iter().all(|e| e.bee.as_deref() == Some("bee_many")));
        assert!(whole(tmp.path(), &t, &key));
    }

    #[tokio::test]
    async fn a_reopened_log_resumes_its_chain_from_the_log() {
        let tmp = TempDir::new().unwrap();
        let key = SigningKey::generate(&mut OsRng);
        {
            let t = TheHum::open(tmp.path(), key.clone(), Config::default()).unwrap();
            t.kept(&tone("hello", 1)).await.unwrap();
            t.kept(&tone("prompt", 2)).await.unwrap();
        }
        let t = TheHum::open(tmp.path(), key.clone(), Config::default()).unwrap();
        assert_eq!(t.kept(&tone("wilt", 3)).await.unwrap(), 3);
        assert!(whole(tmp.path(), &t, &key));
    }

    #[tokio::test]
    async fn a_torn_tail_is_sealed_before_the_next_line() {
        let tmp = TempDir::new().unwrap();
        let key = SigningKey::generate(&mut OsRng);
        let today = day_file(tmp.path(), Utc::now().timestamp_millis());
        {
            let t = TheHum::open(tmp.path(), key.clone(), Config::default()).unwrap();
            t.kept(&tone("hello", 1)).await.unwrap();
        }
        let mut f = OpenOptions::new().append(true).open(&today).unwrap();
        f.write_all(br#"{"chi":"unfurl","rid":"#).unwrap();
        drop(f);

        let t = TheHum::open(tmp.path(), key, Config::default()).unwrap();
        assert_eq!(t.kept(&tone("wilt", 2)).await.unwrap(), 2);
        let held = read::read_all_held(tmp.path()).unwrap();
        assert_eq!(held.events.len(), 2, "the torn line costs only itself");
        assert_eq!(held.unreadable.len(), 1);
    }

    #[tokio::test]
    async fn a_second_humd_cannot_open_a_log_another_keeps() {
        let tmp = TempDir::new().unwrap();
        let _first = TheHum::open(tmp.path(), SigningKey::generate(&mut OsRng), Config::default()).unwrap();
        let second = TheHum::open(tmp.path(), SigningKey::generate(&mut OsRng), Config::default());
        let err = second.err().expect("the second open is refused");
        assert!(err.downcast_ref::<crate::HeldByAnotherHumd>().is_some(), "{err:#}");
    }
}
