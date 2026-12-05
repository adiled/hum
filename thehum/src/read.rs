use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::{Hash32, PubKey, Seq, Sustained, TheHum, canon, sign};

#[derive(Debug, Default)]
pub struct HeardBack {
    pub sustained: Vec<Sustained>,
    pub muffled: Vec<Muffled>,
}

#[derive(Debug, Clone)]
pub struct Muffled {
    pub file: String,
    pub line: usize,
    pub why: String,
}

impl TheHum {
    pub fn range(&self, humd: &str, first: Seq) -> Result<Vec<Sustained>> {
        let mut sustained = all(self.dir())?.sustained;
        sustained.retain(|s| s.humd == humd && s.seq >= first);
        sustained.sort_by_key(|s| s.seq);
        Ok(sustained)
    }

    pub fn replay<F: FnMut(&Sustained)>(&self, mut handler: F) -> Result<()> {
        let mut sustained = all(self.dir())?.sustained;
        sustained.sort_by(|a, b| (&a.humd, a.seq).cmp(&(&b.humd, b.seq)));
        for s in &sustained {
            handler(s);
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

pub fn all(dir: &Path) -> Result<HeardBack> {
    let mut heard = HeardBack::default();
    for path in day_files(dir)? {
        let day = one_day(&path);
        heard.sustained.extend(day.sustained);
        heard.muffled.extend(day.muffled);
    }
    Ok(heard)
}

pub fn one_day(path: &Path) -> HeardBack {
    let mut heard = HeardBack::default();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            heard.muffled.push(Muffled { file: name, line: 0, why: e.to_string() });
            return heard;
        }
    };
    for (at, line) in content.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        for read in every_tone_on_the_line(line) {
            match read {
                Ok(s) => heard.sustained.push(s),
                Err(e) => {
                    heard.muffled.push(Muffled { file: name.clone(), line: at + 1, why: e.to_string() });
                    break;
                }
            }
        }
    }
    heard
}

fn every_tone_on_the_line(line: &str) -> impl Iterator<Item = serde_json::Result<Sustained>> + '_ {
    serde_json::Deserializer::from_str(line).into_iter::<Sustained>()
}

#[derive(Debug, Default)]
pub struct Recollection {
    pub muffled: Vec<Muffled>,
    pub chains: BTreeMap<String, Chain>,
}

#[derive(Debug, Default)]
pub struct Chain {
    pub sustained: usize,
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
            .flat_map(|(humd, chain)| chain.altered.iter().map(move |seq| (humd.as_str(), *seq)))
    }

    pub fn is_whole(&self) -> bool {
        self.muffled.is_empty() && self.chains.values().all(Chain::is_whole)
    }
}

pub fn recollect(heard: &HeardBack, keys: &HashMap<String, PubKey>) -> Recollection {
    let mut by_humd: BTreeMap<&str, Vec<&Sustained>> = BTreeMap::new();
    for s in &heard.sustained {
        by_humd.entry(s.humd.as_str()).or_default().push(s);
    }
    let chains = by_humd
        .into_iter()
        .map(|(humd, sustained)| (humd.to_string(), chain_as_heard(sustained, keys.get(humd))))
        .collect();
    Recollection { muffled: heard.muffled.clone(), chains }
}

fn chain_as_heard(mut sustained: Vec<&Sustained>, key: Option<&PubKey>) -> Chain {
    sustained.sort_by_key(|s| s.seq);
    let mut chain = Chain {
        sustained: sustained.len(),
        first: sustained.first().map(|s| s.seq).unwrap_or(0),
        last: sustained.last().map(|s| s.seq).unwrap_or(0),
        signatures_checked: key.is_some(),
        ..Default::default()
    };
    let mut hashes_at: BTreeMap<Seq, Vec<Hash32>> = BTreeMap::new();
    for s in &sustained {
        let canonical = canon::canonical_bytes_of(s);
        if let Some(key) = key
            && sign::verify_canonical(key, &canonical, &s.sig).is_err()
        {
            chain.altered.push(s.seq);
        }
        hashes_at.entry(s.seq).or_default().push(sign::hash256(&canonical));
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
    for s in &sustained {
        let follows = match s.seq {
            1 => s.prev_hash == hex::encode([0u8; 32]),
            seq => match hashes_at.get(&(seq - 1)) {
                Some(before) => before.iter().any(|h| hex::encode(h) == s.prev_hash),
                None => true,
            },
        };
        if !follows {
            chain.breaks.push(s.seq);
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
    async fn replay_visits_tones_in_chain_order() {
        let tmp = TempDir::new().unwrap();
        let t = TheHum::open(tmp.path(), SigningKey::generate(&mut OsRng), Config::default()).unwrap();
        for n in 1..=5 {
            t.sustained(&tone(n)).await.unwrap();
        }
        let mut seen = Vec::new();
        t.replay(|e| seen.push(e.seq)).unwrap();
        assert_eq!(seen, vec![1, 2, 3, 4, 5]);
        assert_eq!(t.range(t.humd(), 3).unwrap().iter().map(|s| s.seq).collect::<Vec<_>>(), vec![3, 4, 5]);
    }

    #[tokio::test]
    async fn a_missing_tone_is_a_gap_and_an_altered_one_the_only_violation() {
        let tmp = TempDir::new().unwrap();
        let key = SigningKey::generate(&mut OsRng);
        let humd = {
            let t = TheHum::open(tmp.path(), key.clone(), Config::default()).unwrap();
            for n in 1..=4 {
                t.sustained(&tone(n)).await.unwrap();
            }
            t.humd().to_string()
        };
        let path = day_files(tmp.path()).unwrap().pop().unwrap();
        let lines: Vec<String> = std::fs::read_to_string(&path).unwrap().lines().map(String::from).collect();
        let mut third: serde_json::Value = serde_json::from_str(&lines[2]).unwrap();
        third["tone"]["n"] = json!(999);
        let left = [lines[0].clone(), serde_json::to_string(&third).unwrap(), lines[3].clone()];
        std::fs::write(&path, left.join("\n") + "\n").unwrap();

        let keys = HashMap::from([(humd.clone(), key.verifying_key())]);
        let chain = &recollect(&all(tmp.path()).unwrap(), &keys).chains[&humd];
        assert_eq!(chain.gaps, vec![(2, 2)], "a removed tone is a gap");
        assert_eq!(chain.altered, vec![3], "a changed tone is altered");
        assert_eq!(chain.breaks, vec![4], "the tone after a changed one no longer follows it");
    }

    #[tokio::test]
    async fn without_its_humds_key_a_chain_is_recollected_unchecked() {
        let tmp = TempDir::new().unwrap();
        let t = TheHum::open(tmp.path(), SigningKey::generate(&mut OsRng), Config::default()).unwrap();
        t.sustained(&tone(1)).await.unwrap();
        let chain = &recollect(&all(tmp.path()).unwrap(), &HashMap::new()).chains[t.humd()];
        assert!(!chain.signatures_checked);
        assert!(chain.is_whole());
    }

    #[test]
    fn two_tones_glued_on_one_line_are_both_read() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("2026-10-24.ndjson");
        let sustained = |seq: u64| {
            json!({"humd": "humd_a", "seq": seq, "ts_ms": 0, "tone": {"chi": "hello", "rid": HumId::mint().to_string()},
                   "prev_hash": "00", "sig": ""})
        };
        std::fs::write(&path, format!("{}{}\n\n{{\"humd\":\n", sustained(1), sustained(2))).unwrap();
        let heard = one_day(&path);
        assert_eq!(heard.sustained.iter().map(|s| s.seq).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(heard.muffled.len(), 1);
        assert_eq!(heard.muffled[0].line, 3);
    }
}
