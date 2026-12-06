//! What a beekeeper keeps: its flowers, the blooms waiting on each, the
//! visits waiting on each, and what each visit left carrying.
//!
//! A bloom opened on a flower by a bee of another hive waits. A bloom
//! opened on it by a bee of the keeper's own hive is a visit. humd says
//! which bee sounded each tone, its `bid`, and the keeper is given a way
//! to ask which hive a bee was entered under. A visit
//! leaves carrying the oldest waiting bloom, as the words its own bloom
//! grows; the next bloom opened on the visit's sid brings what the
//! carried bloom grows. The keeper adds no words of its own to either.
//!
//! This is the whole of it, with no thrum and no clock: [`Keeper::hear`]
//! takes a tone and gives back the tones to sound.

use std::collections::{HashMap, VecDeque};

use serde_json::{json, Map, Value};
use thrum_core::PetalKind;

/// A visit that brings words while its sid carries no bloom.
pub const NOTHING_CARRIED: &str = "nothing-carried";

struct Waiting {
    sid: String,
    flower: String,
    tone: Value,
}

#[derive(Default)]
struct Bed {
    waiting: VecDeque<Waiting>,
    visits: VecDeque<String>,
}

/// The hive a bee was entered under, by its hid.
pub type HiveOf = Box<dyn Fn(&str) -> Option<String> + Send>;

pub struct Keeper {
    hive: String,
    hive_of: HiveOf,
    flowers: Vec<String>,
    beds: HashMap<String, Bed>,
    carried: HashMap<String, Waiting>,
}

impl Keeper {
    pub fn new(hive: impl Into<String>, flowers: Vec<String>, hive_of: HiveOf) -> Keeper {
        Keeper { hive: hive.into(), hive_of, flowers, beds: HashMap::new(), carried: HashMap::new() }
    }

    pub fn flowers(&self) -> &[String] {
        &self.flowers
    }

    /// What a tone from humd does here, as the tones to sound back.
    pub fn hear(&mut self, tone: &Value) -> Vec<Value> {
        let Some(sid) = tone.get("sid").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
            return Vec::new();
        };
        match tone.get("chi").and_then(Value::as_str) {
            Some("prompt") => self.opened(sid, tone),
            Some("cancel") => self.cancelled(sid),
            _ => Vec::new(),
        }
    }

    /// humd went away, and every open bloom with it.
    pub fn astray(&mut self) {
        self.beds.clear();
        self.carried.clear();
    }

    /// A flower has room while a visit waits on it with no bloom to carry.
    pub fn headroom(&self) -> Value {
        let free: usize = self.beds.values().map(|b| b.visits.len().saturating_sub(b.waiting.len())).sum();
        let held: usize = self.beds.values().map(|b| b.waiting.len()).sum::<usize>() + self.carried.len();
        json!({ "freeSlots": free, "totalSlots": (free + held).max(1) })
    }

    fn opened(&mut self, sid: &str, tone: &Value) -> Vec<Value> {
        let Some(flower) = self.flower_of(tone) else {
            return vec![broke(sid, "no-flower", "this keeper keeps no such flower")];
        };
        let words = words_of(tone);
        let mut out = if self.is_ours(tone) {
            self.visit(sid, &flower, &words)
        } else {
            self.wait(sid, &flower, &words, tone)
        };
        let beds: Vec<String> = self.beds.keys().cloned().collect();
        for flower in beds {
            self.cross(&flower, &mut out);
        }
        out
    }

    fn visit(&mut self, sid: &str, flower: &str, words: &str) -> Vec<Value> {
        let mut out = Vec::new();
        match self.carried.remove(sid) {
            Some(bloom) if words.is_empty() => {
                self.beds.entry(bloom.flower.clone()).or_default().waiting.push_front(bloom);
            }
            Some(bloom) => out.extend(grown(&bloom.sid, words, None)),
            None if !words.is_empty() => {
                return vec![broke(sid, NOTHING_CARRIED, "these words grow no bloom: this sid carries none")];
            }
            None => {}
        }
        let bed = self.beds.entry(flower.to_string()).or_default();
        if !bed.visits.iter().any(|v| v == sid) {
            bed.visits.push_back(sid.to_string());
        }
        out
    }

    fn wait(&mut self, sid: &str, flower: &str, words: &str, tone: &Value) -> Vec<Value> {
        if words.is_empty() {
            let grafted = tone.get("graft").and_then(Value::as_array).is_some_and(|g| !g.is_empty());
            return vec![if grafted {
                broke(sid, "cannot-grow-on", "a flower grows only from new words")
            } else {
                broke(sid, "empty-prompt", "the bloom opened with no words")
            }];
        }
        let bloom = Waiting { sid: sid.to_string(), flower: flower.to_string(), tone: tone.clone() };
        let bed = self.beds.entry(flower.to_string()).or_default();
        match bed.waiting.iter_mut().find(|w| w.sid == sid) {
            Some(already) => *already = bloom,
            None => bed.waiting.push_back(bloom),
        }
        Vec::new()
    }

    /// First opened, first visited: the oldest visit leaves carrying the
    /// oldest waiting bloom, while there is one of each.
    fn cross(&mut self, flower: &str, out: &mut Vec<Value>) {
        loop {
            let Some(bed) = self.beds.get_mut(flower) else { return };
            if bed.waiting.is_empty() || bed.visits.is_empty() {
                return;
            }
            let (Some(visit), Some(bloom)) = (bed.visits.pop_front(), bed.waiting.pop_front()) else { return };
            let carrying = json!({ self.hive.clone(): self.carrying(&bloom) });
            out.extend(grown(&visit, &words_of(&bloom.tone), Some(carrying)));
            self.carried.insert(visit, bloom);
        }
    }

    fn cancelled(&mut self, sid: &str) -> Vec<Value> {
        let mut gone = false;
        for bed in self.beds.values_mut() {
            let before = bed.waiting.len() + bed.visits.len();
            bed.waiting.retain(|w| w.sid != sid);
            bed.visits.retain(|v| v != sid);
            gone |= bed.waiting.len() + bed.visits.len() != before;
        }
        let before = self.carried.len();
        self.carried.retain(|_, bloom| bloom.sid != sid);
        gone |= self.carried.len() != before;
        if gone { vec![wilted(sid, "cancel")] } else { Vec::new() }
    }

    fn flower_of(&self, tone: &Value) -> Option<String> {
        match tone.get("modelId").and_then(Value::as_str).filter(|m| !m.is_empty()) {
            Some(model) => self.flowers.iter().find(|f| *f == model).cloned(),
            None => self.flowers.first().cloned(),
        }
    }

    /// humd says which bee opened a bloom. One entered under this
    /// keeper's own hive is a visit.
    fn is_ours(&self, tone: &Value) -> bool {
        self.opener_hive(tone).as_deref() == Some(self.hive.as_str())
    }

    fn opener_hive(&self, tone: &Value) -> Option<String> {
        (self.hive_of)(tone.get("bid").and_then(Value::as_str)?)
    }

    /// What a visit carries beside the words: the bloom's sid and flower,
    /// the bee that opened it and its hive where known, the words it was
    /// given first, and the blooms before it.
    fn carrying(&self, bloom: &Waiting) -> Value {
        let mut c = Map::new();
        c.insert("sid".into(), json!(bloom.sid));
        c.insert("flower".into(), json!(bloom.flower));
        if let Some(hive) = self.opener_hive(&bloom.tone) {
            c.insert("hive".into(), json!(hive));
        }
        for key in ["bid", "systemPrompt", "graft"] {
            if let Some(v) = bloom.tone.get(key) {
                c.insert(key.into(), v.clone());
            }
        }
        Value::Object(c)
    }
}

/// The words a bloom opened with: its text petals, or its `text`.
pub fn words_of(tone: &Value) -> String {
    let petals: Vec<&str> = tone
        .get("content")
        .and_then(Value::as_array)
        .map(|petals| {
            petals
                .iter()
                .filter(|p| p.get("kind").and_then(Value::as_str) == Some(PetalKind::Text.as_str()))
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .filter(|t| !t.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if petals.is_empty() {
        tone.get("text").and_then(Value::as_str).unwrap_or("").to_string()
    } else {
        petals.join("\n")
    }
}

fn grown(sid: &str, words: &str, ext: Option<Value>) -> Vec<Value> {
    let kind = PetalKind::Text.as_str();
    let mut petal = json!({ "chi": "unfurl", "sid": sid, "petal": 0, "kind": kind, "text": words });
    if let Some(ext) = ext {
        petal["ext"] = ext;
    }
    vec![petal, json!({ "chi": "unfurl", "sid": sid, "petal": 0, "kind": kind, "closed": true }), wilted(sid, "stop")]
}

fn wilted(sid: &str, reason: &str) -> Value {
    json!({ "chi": "wilt", "sid": sid, "reason": reason })
}

fn broke(sid: &str, code: &str, message: &str) -> Value {
    json!({ "chi": "error", "sid": sid, "code": code, "message": message })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HIVE: &str = "beekeeper";

    fn keeper() -> Keeper {
        let hive_of = |bid: &str| match bid {
            "bee_near" => Some(HIVE.to_string()),
            "bee_far" => Some("openai-server".to_string()),
            _ => None,
        };
        Keeper::new(HIVE, vec!["flora".into()], Box::new(hive_of))
    }

    fn bloom(sid: &str, words: &str) -> Value {
        json!({"chi": "prompt", "sid": sid, "modelId": "flora", "content": [{"kind": "text", "text": words}],
               "bid": "bee_far"})
    }

    fn visit(sid: &str, words: &str) -> Value {
        let mut tone = json!({"chi": "prompt", "sid": sid, "modelId": "flora", "bid": "bee_near"});
        if !words.is_empty() {
            tone["text"] = json!(words);
        }
        tone
    }

    fn said(tones: &[Value], sid: &str) -> Option<String> {
        let words: Vec<&str> = tones.iter().filter(|t| t["chi"] == "unfurl" && t["sid"] == sid).filter_map(|t| t["text"].as_str()).collect();
        (!words.is_empty()).then(|| words.concat())
    }

    fn ended(tones: &[Value], sid: &str) -> Option<String> {
        tones.iter().find(|t| t["sid"] == sid && (t["chi"] == "wilt" || t["chi"] == "error")).map(|t| {
            format!("{} {}", t["chi"].as_str().unwrap(), t["reason"].as_str().or(t["code"].as_str()).unwrap())
        })
    }

    #[test]
    fn a_bloom_waits_until_a_visit_carries_it_and_the_next_visit_brings_what_it_grows() {
        let mut k = keeper();
        assert!(k.hear(&bloom("a", "what flowers today?")).is_empty(), "a bloom with no visit waits");

        let carried = k.hear(&visit("v", ""));
        assert_eq!(said(&carried, "v").as_deref(), Some("what flowers today?"));
        assert_eq!(ended(&carried, "v").as_deref(), Some("wilt stop"));
        assert_eq!(ended(&carried, "a"), None, "the bloom stays open while it is carried");

        let brought = k.hear(&visit("v", "clover"));
        assert_eq!(said(&brought, "a").as_deref(), Some("clover"));
        assert_eq!(ended(&brought, "a").as_deref(), Some("wilt stop"));
        assert_eq!(ended(&brought, "v"), None, "the visit waits for the next bloom");
    }

    #[test]
    fn a_visit_that_came_first_waits_and_carries_the_bloom_as_it_opens() {
        let mut k = keeper();
        assert!(k.hear(&visit("v", "")).is_empty());
        let carried = k.hear(&bloom("a", "hello"));
        assert_eq!(said(&carried, "v").as_deref(), Some("hello"));
    }

    #[test]
    fn the_keeper_adds_no_words_and_carries_the_rest_beside_them() {
        let mut k = keeper();
        let mut asked = bloom("a", "words");
        asked["systemPrompt"] = json!("be brief");
        asked["graft"] = json!([{"content": [{"kind": "text", "text": "before"}], "grew": [{"kind": "text", "text": "after"}]}]);
        k.hear(&asked);
        let carried = k.hear(&visit("v", ""));
        assert_eq!(said(&carried, "v").as_deref(), Some("words"));
        let beside = &carried[0]["ext"][HIVE];
        assert_eq!(beside["sid"], "a");
        assert_eq!(beside["flower"], "flora");
        assert_eq!(beside["bid"], "bee_far");
        assert_eq!(beside["hive"], "openai-server");
        assert_eq!(beside["systemPrompt"], "be brief");
        assert_eq!(beside["graft"], asked["graft"]);
    }

    #[test]
    fn first_opened_is_first_visited() {
        let mut k = keeper();
        k.hear(&bloom("a", "first"));
        k.hear(&bloom("b", "second"));
        assert_eq!(said(&k.hear(&visit("v", "")), "v").as_deref(), Some("first"));
        let next = k.hear(&visit("v", "one"));
        assert_eq!(said(&next, "a").as_deref(), Some("one"));
        assert_eq!(said(&next, "v").as_deref(), Some("second"), "the visit that brought an answer leaves with the next bloom");
        assert_eq!(said(&k.hear(&visit("v", "two")), "b").as_deref(), Some("two"));
    }

    #[test]
    fn two_visits_each_bring_what_the_bloom_they_carried_grows() {
        let mut k = keeper();
        k.hear(&bloom("a", "for the first"));
        k.hear(&bloom("b", "for the second"));
        assert_eq!(said(&k.hear(&visit("v1", "")), "v1").as_deref(), Some("for the first"));
        assert_eq!(said(&k.hear(&visit("v2", "")), "v2").as_deref(), Some("for the second"));
        assert_eq!(said(&k.hear(&visit("v2", "second's")), "b").as_deref(), Some("second's"));
        assert_eq!(said(&k.hear(&visit("v1", "first's")), "a").as_deref(), Some("first's"));
    }

    #[test]
    fn a_visit_with_no_words_sets_down_what_it_carried_and_takes_it_up_again() {
        let mut k = keeper();
        k.hear(&bloom("a", "again"));
        k.hear(&bloom("b", "later"));
        k.hear(&visit("v", ""));
        assert_eq!(said(&k.hear(&visit("v", "")), "v").as_deref(), Some("again"), "it is still the oldest");
    }

    #[test]
    fn words_with_no_bloom_carried_break_the_visit_off() {
        let mut k = keeper();
        assert_eq!(ended(&k.hear(&visit("v", "to no one")), "v").as_deref(), Some("error nothing-carried"));
    }

    #[test]
    fn a_cancel_closes_a_waiting_bloom_and_a_carried_one() {
        let mut k = keeper();
        k.hear(&bloom("a", "waiting"));
        assert_eq!(ended(&k.hear(&json!({"chi": "cancel", "sid": "a"})), "a").as_deref(), Some("wilt cancel"));
        assert!(k.hear(&visit("v", "")).is_empty(), "nothing is left to carry");

        k.hear(&bloom("b", "carried"));
        assert_eq!(ended(&k.hear(&json!({"chi": "cancel", "sid": "b"})), "b").as_deref(), Some("wilt cancel"));
        assert_eq!(ended(&k.hear(&visit("v", "too late")), "v").as_deref(), Some("error nothing-carried"));
    }

    #[test]
    fn a_cancelled_visit_carries_nothing() {
        let mut k = keeper();
        k.hear(&visit("v", ""));
        assert_eq!(ended(&k.hear(&json!({"chi": "cancel", "sid": "v"})), "v").as_deref(), Some("wilt cancel"));
        assert!(k.hear(&bloom("a", "still waiting")).is_empty());
        assert!(k.hear(&json!({"chi": "cancel", "sid": "unknown"})).is_empty());
    }

    #[test]
    fn a_flower_has_room_while_a_visit_waits_on_it() {
        let mut k = keeper();
        assert_eq!(k.headroom(), json!({"freeSlots": 0, "totalSlots": 1}));
        k.hear(&visit("v", ""));
        assert_eq!(k.headroom(), json!({"freeSlots": 1, "totalSlots": 1}));
        k.hear(&bloom("a", "carried at once"));
        assert_eq!(k.headroom(), json!({"freeSlots": 0, "totalSlots": 1}));
        k.hear(&bloom("b", "waiting"));
        assert_eq!(k.headroom(), json!({"freeSlots": 0, "totalSlots": 2}));
    }

    #[test]
    fn a_bloom_from_no_bee_the_keeper_knows_waits() {
        let mut k = keeper();
        k.hear(&bloom("a", "waiting"));
        let mut unnamed = bloom("b", "no one said who opened me");
        unnamed.as_object_mut().unwrap().remove("bid");
        assert!(k.hear(&unnamed).is_empty(), "it waits like any other");
        let mut stranger = bloom("c", "from a bee entered nowhere here");
        stranger["bid"] = json!("bee_unknown");
        assert!(k.hear(&stranger).is_empty());
        assert_eq!(k.headroom()["totalSlots"], 3);
    }

    #[test]
    fn a_bloom_with_no_words_breaks_off() {
        let mut k = keeper();
        let mut empty = bloom("a", "");
        assert_eq!(ended(&k.hear(&empty), "a").as_deref(), Some("error empty-prompt"));
        empty["graft"] = json!([{"content": [{"kind": "text", "text": "before"}]}]);
        assert_eq!(ended(&k.hear(&empty), "a").as_deref(), Some("error cannot-grow-on"));
        assert_eq!(ended(&k.hear(&json!({"chi": "prompt", "sid": "x", "modelId": "rose", "text": "hi"})), "x").as_deref(), Some("error no-flower"));
    }

    #[test]
    fn humd_going_away_takes_every_open_bloom() {
        let mut k = keeper();
        k.hear(&bloom("a", "lost"));
        k.hear(&visit("v", ""));
        k.astray();
        assert_eq!(k.headroom(), json!({"freeSlots": 0, "totalSlots": 1}));
        assert_eq!(ended(&k.hear(&visit("v", "an answer")), "v").as_deref(), Some("error nothing-carried"));
    }
}
