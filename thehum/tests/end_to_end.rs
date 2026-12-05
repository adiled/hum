use std::collections::HashMap;

use ed25519_dalek::SigningKey;
use rand::rngs::OsRng;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::broadcast::error::TryRecvError;

use thehum::{Config, HumId, TheHum, read, recollect};

fn fresh_key() -> SigningKey {
    SigningKey::generate(&mut OsRng)
}

fn tone(chi: &str, sid: &HumId, body: Value) -> Value {
    let mut tone = json!({"chi": chi, "rid": HumId::mint().to_string(), "sid": sid.to_string()});
    if let (Some(t), Some(b)) = (tone.as_object_mut(), body.as_object()) {
        t.extend(b.clone());
    }
    tone
}

#[tokio::test]
async fn a_bloom_kept_and_reopened_replays_as_it_was_kept() {
    let tmp = TempDir::new().unwrap();
    let key = fresh_key();
    let sid = HumId::mint();
    let sounded = [
        ("bee_forager", tone("prompt", &sid, json!({"text": "hi there"}))),
        ("bee_nurse", tone("unfurl", &sid, json!({"text": "he"}))),
        ("bee_nurse", tone("unfurl", &sid, json!({"text": "llo"}))),
        ("bee_nurse", tone("tendril-reach", &sid, json!({"name": "fs.read", "args": {"path": "/tmp/x"}}))),
        ("bee_attendant", tone("tendril-result", &sid, json!({"output": "42"}))),
        ("bee_nurse", tone("wilt", &sid, json!({"reason": "end"}))),
    ];

    let originals = {
        let t = TheHum::open(tmp.path(), key.clone(), Config::default()).unwrap();
        for (bee, tone) in &sounded {
            t.kept_from(bee, tone).await.unwrap();
        }
        t.kept(&tone("echo", &sid, json!({"ok": true}))).await.unwrap();
        t.range(t.author(), 0).unwrap()
    };
    assert_eq!(originals.len(), sounded.len() + 1);

    let second = TheHum::open(tmp.path(), key.clone(), Config::default()).unwrap();
    let mut seen = Vec::new();
    second.replay(|e| seen.push(e.clone())).unwrap();
    assert_eq!(seen.len(), originals.len());
    for (a, b) in originals.iter().zip(&seen) {
        assert_eq!((a.seq, &a.body, &a.bee), (b.seq, &b.body, &b.bee));
        assert_eq!((a.ts_ms, &a.prev_hash, &a.sig), (b.ts_ms, &b.prev_hash, &b.sig));
        assert_eq!(a.sid.as_ref(), Some(&sid));
    }
    for ((bee, tone), kept) in sounded.iter().zip(&originals) {
        assert_eq!(kept.bee.as_deref(), Some(*bee), "each tone names the bee that sounded it");
        assert_eq!(&kept.body, tone, "the tone is kept whole");
    }
    assert_eq!(originals.last().unwrap().bee, None, "a tone humd sounded itself names no bee");

    let keys = HashMap::from([(second.author().to_string(), key.verifying_key())]);
    let recalled = recollect(&read::read_all_held(tmp.path()).unwrap(), &keys);
    assert!(recalled.is_whole(), "{recalled:?}");
}

#[tokio::test]
async fn two_blooms_sounded_together_each_replay_whole_and_in_order() {
    let tmp = TempDir::new().unwrap();
    let t = TheHum::open(tmp.path(), fresh_key(), Config::default()).unwrap();
    let (a, b) = (HumId::mint(), HumId::mint());
    let in_a = ["hello", "prompt", "unfurl", "unfurl", "wilt"];
    let in_b = ["hello", "prompt", "tendril-reach", "tendril-result", "wilt"];
    for (chi_a, chi_b) in in_a.iter().zip(&in_b) {
        t.kept(&tone(chi_a, &a, json!({}))).await.unwrap();
        t.kept(&tone(chi_b, &b, json!({}))).await.unwrap();
    }

    let mut by_bloom: HashMap<HumId, Vec<(u64, String)>> = HashMap::new();
    t.replay(|e| by_bloom.entry(e.sid.clone().unwrap()).or_default().push((e.seq, e.chi.clone())))
        .unwrap();
    for (sid, sounded) in [(&a, &in_a), (&b, &in_b)] {
        let kept = &by_bloom[sid];
        assert_eq!(kept.iter().map(|(_, chi)| chi.as_str()).collect::<Vec<_>>(), sounded);
        assert!(kept.windows(2).all(|w| w[0].0 < w[1].0), "a bloom's tones keep their order");
    }
}

#[tokio::test]
async fn a_changed_line_is_altered_and_nothing_else_refuses() {
    let tmp = TempDir::new().unwrap();
    let key = fresh_key();
    let t = TheHum::open(tmp.path(), key.clone(), Config::default()).unwrap();
    let sid = HumId::mint();
    for i in 1..=3 {
        t.kept(&tone("unfurl", &sid, json!({"i": i}))).await.unwrap();
    }
    let path = read::day_files(tmp.path()).unwrap().pop().unwrap();
    let mut lines: Vec<String> = std::fs::read_to_string(&path).unwrap().lines().map(String::from).collect();
    let mut middle: Value = serde_json::from_str(&lines[1]).unwrap();
    middle["body"]["i"] = json!(999);
    lines[1] = serde_json::to_string(&middle).unwrap();
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();

    let keys = HashMap::from([(t.author().to_string(), key.verifying_key())]);
    let recalled = recollect(&read::read_all_held(tmp.path()).unwrap(), &keys);
    assert_eq!(recalled.altered().collect::<Vec<_>>(), vec![(t.author(), 2)]);
}

#[tokio::test]
async fn a_lagging_tail_is_told_it_lagged() {
    let tmp = TempDir::new().unwrap();
    let t = TheHum::open(tmp.path(), fresh_key(), Config::default()).unwrap();
    let mut rx = t.tail();
    let sid = HumId::mint();
    for i in 1..=1500 {
        t.keep(&tone("unfurl", &sid, json!({"i": i})));
    }
    t.flush().await;

    let mut saw_lagged = false;
    let mut received = 0usize;
    loop {
        match rx.try_recv() {
            Ok(_) => received += 1,
            Err(TryRecvError::Lagged(_)) => saw_lagged = true,
            Err(TryRecvError::Empty) | Err(TryRecvError::Closed) => break,
        }
    }
    assert!(saw_lagged, "a lagging receiver must see a Lagged error");
    assert!(received > 0, "the tail still yields events after lag");
}
