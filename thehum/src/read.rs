use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::{Event, Hash32, PubKey, Seq, TheHum, canon, sign};

#[derive(Debug, Default)]
pub struct Held {
    pub events: Vec<Event>,
    pub unreadable: Vec<Unreadable>,
}

#[derive(Debug, Clone)]
pub struct Unreadable {
    pub file: String,
    pub line: usize,
    pub why: String,
}

impl TheHum {
    pub fn range(&self, author: &str, first: Seq) -> Result<Vec<Event>> {
        let mut events = read_all_held(self.dir())?.events;
        events.retain(|e| e.author == author && e.seq >= first);
        events.sort_by_key(|e| e.seq);
        Ok(events)
    }

    pub fn replay<F: FnMut(&Event)>(&self, mut handler: F) -> Result<()> {
        let mut events = read_all_held(self.dir())?.events;
        events.sort_by(|a, b| (&a.author, a.seq).cmp(&(&b.author, b.seq)));
        for e in &events {
            handler(e);
        }
        Ok(())
    }
}

pub fn day_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("read {}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some(hum_paths::THEHUM_NDJSON_EXT))
        .collect();
    files.sort();
    Ok(files)
}

pub fn read_all_held(dir: &Path) -> Result<Held> {
    let mut held = Held::default();
    for path in day_files(dir)? {
        let file = read_day_file(&path);
        held.events.extend(file.events);
        held.unreadable.extend(file.unreadable);
    }
    Ok(held)
}

pub fn read_day_file(path: &Path) -> Held {
    let mut held = Held::default();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            held.unreadable.push(Unreadable { file: name, line: 0, why: e.to_string() });
            return held;
        }
    };
    for (at, line) in content.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        for event in every_event_on_the_line(line) {
            match event {
                Ok(e) => held.events.push(e),
                Err(e) => {
                    held.unreadable.push(Unreadable { file: name.clone(), line: at + 1, why: e.to_string() });
                    break;
                }
            }
        }
    }
    held
}

fn every_event_on_the_line(line: &str) -> impl Iterator<Item = serde_json::Result<Event>> + '_ {
    serde_json::Deserializer::from_str(line).into_iter::<Event>()
}

#[derive(Debug, Default)]
pub struct Recollection {
    pub unreadable: Vec<Unreadable>,
    pub chains: BTreeMap<String, Chain>,
}

#[derive(Debug, Default)]
pub struct Chain {
    pub kept: usize,
    pub first: Seq,
    pub last: Seq,
    pub gaps: Vec<(Seq, Seq)>,
    pub repeats: Vec<Seq>,
    pub breaks: Vec<Seq>,
    pub altered: Vec<Seq>,
    pub signatures_checked: bool,
}

impl Chain {
    pub fn is_whole(&self) -> bool {
        self.gaps.is_empty() && self.repeats.is_empty() && self.breaks.is_empty() && self.altered.is_empty()
    }
}

impl Recollection {
    pub fn altered(&self) -> impl Iterator<Item = (&str, Seq)> {
        self.chains
            .iter()
            .flat_map(|(author, chain)| chain.altered.iter().map(move |seq| (author.as_str(), *seq)))
    }

    pub fn is_whole(&self) -> bool {
        self.unreadable.is_empty() && self.chains.values().all(Chain::is_whole)
    }
}

pub fn recollect(held: &Held, keys: &HashMap<String, PubKey>) -> Recollection {
    let mut by_author: BTreeMap<&str, Vec<&Event>> = BTreeMap::new();
    for e in &held.events {
        by_author.entry(e.author.as_str()).or_default().push(e);
    }
    let chains = by_author
        .into_iter()
        .map(|(author, events)| (author.to_string(), chain_as_held(events, keys.get(author))))
        .collect();
    Recollection { unreadable: held.unreadable.clone(), chains }
}

fn chain_as_held(mut events: Vec<&Event>, key: Option<&PubKey>) -> Chain {
    events.sort_by_key(|e| e.seq);
    let mut chain = Chain {
        kept: events.len(),
        first: events.first().map(|e| e.seq).unwrap_or(0),
        last: events.last().map(|e| e.seq).unwrap_or(0),
        signatures_checked: key.is_some(),
        ..Default::default()
    };
    let mut hashes_at: BTreeMap<Seq, Vec<Hash32>> = BTreeMap::new();
    for e in &events {
        let canonical = canon::canonical_bytes_of(e);
        if let Some(key) = key
            && sign::verify_canonical(key, &canonical, &e.sig).is_err()
        {
            chain.altered.push(e.seq);
        }
        hashes_at.entry(e.seq).or_default().push(sign::hash256(&canonical));
    }
    if chain.first > 1 {
        chain.gaps.push((1, chain.first - 1));
    }
    let mut expected = chain.first;
    for (&seq, hashes) in &hashes_at {
        if seq > expected {
            chain.gaps.push((expected, seq - 1));
        }
        if hashes.len() > 1 {
            chain.repeats.push(seq);
        }
        expected = seq + 1;
    }
    for e in &events {
        let follows = match e.seq {
            1 => e.prev_hash == hex::encode([0u8; 32]),
            seq => match hashes_at.get(&(seq - 1)) {
                Some(before) => before.iter().any(|h| hex::encode(h) == e.prev_hash),
                None => true,
            },
        };
        if !follows {
            chain.breaks.push(e.seq);
        }
    }
    chain
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, HumId, TheHum};
    use ed25519_dalek::SigningKey;
    use rand::rngs::OsRng;
    use serde_json::json;
    use tempfile::TempDir;

    fn tone(n: u64) -> serde_json::Value {
        json!({"chi": "unfurl", "rid": HumId::mint().to_string(), "n": n})
    }

    #[tokio::test]
    async fn replay_visits_events_in_chain_order() {
        let tmp = TempDir::new().unwrap();
        let t = TheHum::open(tmp.path(), SigningKey::generate(&mut OsRng), Config::default()).unwrap();
        for n in 1..=5 {
            t.kept(&tone(n)).await.unwrap();
        }
        let mut seen = Vec::new();
        t.replay(|e| seen.push(e.seq)).unwrap();
        assert_eq!(seen, vec![1, 2, 3, 4, 5]);
        assert_eq!(t.range(t.author(), 3).unwrap().iter().map(|e| e.seq).collect::<Vec<_>>(), vec![3, 4, 5]);
    }

    #[tokio::test]
    async fn a_missing_event_is_a_gap_and_an_altered_one_the_only_violation() {
        let tmp = TempDir::new().unwrap();
        let key = SigningKey::generate(&mut OsRng);
        let author = {
            let t = TheHum::open(tmp.path(), key.clone(), Config::default()).unwrap();
            for n in 1..=4 {
                t.kept(&tone(n)).await.unwrap();
            }
            t.author().to_string()
        };
        let path = day_files(tmp.path()).unwrap().pop().unwrap();
        let lines: Vec<String> = std::fs::read_to_string(&path).unwrap().lines().map(String::from).collect();
        let mut third: serde_json::Value = serde_json::from_str(&lines[2]).unwrap();
        third["body"]["n"] = json!(999);
        let kept = [lines[0].clone(), serde_json::to_string(&third).unwrap(), lines[3].clone()];
        std::fs::write(&path, kept.join("\n") + "\n").unwrap();

        let keys = HashMap::from([(author.clone(), key.verifying_key())]);
        let chain = &recollect(&read_all_held(tmp.path()).unwrap(), &keys).chains[&author];
        assert_eq!(chain.gaps, vec![(2, 2)], "a removed event is a gap");
        assert_eq!(chain.altered, vec![3], "a changed event is a change");
        assert_eq!(chain.breaks, vec![4], "the event after a changed one no longer follows it");
    }

    #[tokio::test]
    async fn without_its_authors_key_a_chain_is_recollected_unchecked() {
        let tmp = TempDir::new().unwrap();
        let t = TheHum::open(tmp.path(), SigningKey::generate(&mut OsRng), Config::default()).unwrap();
        t.kept(&tone(1)).await.unwrap();
        let chain = &recollect(&read_all_held(tmp.path()).unwrap(), &HashMap::new()).chains[t.author()];
        assert!(!chain.signatures_checked);
        assert!(chain.is_whole());
    }

    #[test]
    fn two_events_on_one_line_are_both_read() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("2026-10-24.ndjson");
        let event = |seq: u64| {
            json!({"chi": "hello", "rid": HumId::mint().to_string(), "body": {}, "author": "humd_a",
                   "seq": seq, "ts_ms": 0, "prev_hash": "00", "sig": ""})
        };
        std::fs::write(&path, format!("{}{}\n\n{{\"chi\":\n", event(1), event(2))).unwrap();
        let held = read_day_file(&path);
        assert_eq!(held.events.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(held.unreadable.len(), 1);
        assert_eq!(held.unreadable[0].line, 3);
    }
}
