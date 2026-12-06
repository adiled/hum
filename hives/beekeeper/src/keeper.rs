use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::{bail, Result};
use async_trait::async_trait;
use hum_nest::{Cell, Egg, Nest, Nurse, Propensity};
use serde_json::{json, Map, Value};
use thrum_core::PetalKind;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

pub const NOTHING_TO_GROW: &str = "nothing-to-grow";

pub type HiveOf = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub struct Keeper {
    hive: String,
    hive_of: HiveOf,
    flowers: Vec<String>,
    cells: Mutex<HashMap<String, mpsc::UnboundedSender<String>>>,
}

impl Keeper {
    pub fn new(hive: impl Into<String>, flowers: Vec<String>, hive_of: HiveOf) -> Keeper {
        Keeper { hive: hive.into(), hive_of, flowers, cells: Mutex::new(HashMap::new()) }
    }

    pub fn flowers(&self) -> &[String] {
        &self.flowers
    }

    fn flower_of(&self, tone: &Value) -> Option<String> {
        match tone.get("modelId").and_then(Value::as_str).filter(|m| !m.is_empty()) {
            Some(model) => self.flowers.iter().find(|f| *f == model).cloned(),
            None => self.flowers.first().cloned(),
        }
    }

    fn opened_by_own_hive(&self, tone: &Value) -> bool {
        tone.get("bid").and_then(Value::as_str).and_then(|bid| (self.hive_of)(bid)).as_deref() == Some(self.hive.as_str())
    }

    fn cell_opened(&self, sid: &str, tone: &Value, nest: &Nest) {
        let Some(flower) = self.flower_of(tone) else {
            nest.sound(broke(sid, "no-flower", "this keeper keeps no such flower"));
            return;
        };
        let words = words_of(tone);
        let mut cells = self.cells.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(opened) = cells.get(sid) {
            if opened.send(words.clone()).is_ok() {
                return;
            }
            cells.remove(sid);
        }
        if !words.is_empty() {
            nest.sound(broke(sid, NOTHING_TO_GROW, "these words grow no bloom: none is in this cell"));
            return;
        }
        let (opened, opens) = mpsc::unbounded_channel();
        let (feed, fed) = mpsc::channel(8);
        let (grew, mmm) = mpsc::channel(8);
        let (left, emerged) = oneshot::channel();
        let silence = CancellationToken::new();
        cells.insert(sid.to_string(), opened);
        tokio::spawn(cross(Crossing {
            sid: sid.to_string(),
            flower: flower.clone(),
            hive: self.hive.clone(),
            hive_of: self.hive_of.clone(),
            nest: nest.clone(),
            opens,
            fed,
            grew,
            left,
            stilled: silence.clone(),
        }));
        nest.take(Cell { mark: None, model: flower, open: true, feed, mmm: Arc::new(tokio::sync::Mutex::new(mmm)), emerged, ephemeral: false, silence });
    }

    fn cell_left(&self, sid: &str) -> bool {
        self.cells.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(sid).is_some()
    }
}

#[async_trait]
impl Nurse for Keeper {
    fn ephemeral(&self) -> bool {
        false
    }

    fn propensity(&self) -> Propensity {
        Propensity::StatelessPerCall
    }

    fn raises(&self) -> bool {
        false
    }

    async fn raise(&self, _egg: Egg) -> Result<Cell> {
        bail!("a keeper raises no cell: its cells are blooms its own hive opens")
    }

    fn hears(&self, tone: &Value, nest: &Nest) -> bool {
        let Some(sid) = tone.get("sid").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
            return false;
        };
        match tone.get("chi").and_then(Value::as_str) {
            Some("prompt") if self.opened_by_own_hive(tone) => {
                self.cell_opened(sid, tone, nest);
                true
            }
            Some("cancel") if self.cell_left(sid) => {
                nest.sound(wilted(sid, "cancel"));
                true
            }
            _ => false,
        }
    }
}

struct Crossing {
    sid: String,
    flower: String,
    hive: String,
    hive_of: HiveOf,
    nest: Nest,
    opens: mpsc::UnboundedReceiver<String>,
    fed: mpsc::Receiver<Value>,
    grew: mpsc::Sender<Value>,
    left: oneshot::Sender<i32>,
    stilled: CancellationToken,
}

impl Crossing {
    fn carries(&self, bloom: &Value) {
        let beside = json!({ self.hive.clone(): self.beside_the_words(bloom) });
        let kind = PetalKind::Text.as_str();
        self.nest.sound(json!({ "chi": "unfurl", "sid": self.sid, "petal": 0, "kind": kind, "text": words_of(bloom), "ext": beside }));
        self.nest.sound(json!({ "chi": "unfurl", "sid": self.sid, "petal": 0, "kind": kind, "closed": true }));
        self.nest.sound(wilted(&self.sid, "stop"));
    }

    fn beside_the_words(&self, bloom: &Value) -> Value {
        let mut beside = Map::new();
        if let Some(sid) = bloom.get("sid") {
            beside.insert("sid".into(), sid.clone());
        }
        beside.insert("flower".into(), json!(self.flower));
        if let Some(hive) = bloom.get("bid").and_then(Value::as_str).and_then(|bid| (self.hive_of)(bid)) {
            beside.insert("hive".into(), json!(hive));
        }
        for key in ["bid", "systemPrompt", "graft"] {
            if let Some(v) = bloom.get(key) {
                beside.insert(key.into(), v.clone());
            }
        }
        Value::Object(beside)
    }

    async fn grows(&self, words: &str) {
        let kind = PetalKind::Text.as_str();
        for tone in [
            json!({ "chi": "unfurl", "petal": 0, "kind": kind, "text": words }),
            json!({ "chi": "unfurl", "petal": 0, "kind": kind, "closed": true }),
            json!({ "chi": "wilt", "reason": "stop" }),
        ] {
            if self.grew.send(tone).await.is_err() {
                return;
            }
        }
    }
}

async fn cross(mut crossing: Crossing) {
    let mut growing: Option<Value> = None;
    loop {
        tokio::select! {
            _ = crossing.stilled.cancelled() => break,
            fed = crossing.fed.recv() => match fed {
                Some(tone) => match tone.get("chi").and_then(Value::as_str) {
                    Some("prompt") => {
                        crossing.carries(&tone);
                        growing = Some(tone);
                    }
                    Some("cancel") => growing = None,
                    _ => {}
                },
                None => break,
            },
            words = crossing.opens.recv() => match words {
                Some(words) if words.is_empty() => {
                    if let Some(bloom) = &growing {
                        crossing.carries(bloom);
                    }
                }
                Some(words) => match growing.take() {
                    Some(_) => crossing.grows(&words).await,
                    None => crossing.nest.sound(broke(&crossing.sid, NOTHING_TO_GROW, "these words grow no bloom: none is in this cell")),
                },
                None => break,
            },
        }
    }
    let Crossing { grew, left, .. } = crossing;
    drop(grew);
    let _ = left.send(0);
}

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

fn wilted(sid: &str, reason: &str) -> Value {
    json!({ "chi": "wilt", "sid": sid, "reason": reason })
}

fn broke(sid: &str, code: &str, message: &str) -> Value {
    json!({ "chi": "error", "sid": sid, "code": code, "message": message })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_nest::{Ground, NestConfig};
    use std::time::Duration;

    const HIVE: &str = "beekeeper";

    struct Hosting {
        keeper: Arc<Keeper>,
        nest: Nest,
        sounded: Arc<Mutex<Vec<Value>>>,
    }

    impl Hosting {
        fn new() -> Hosting {
            let hive_of = |bid: &str| match bid {
                "bee_near" => Some(HIVE.to_string()),
                "bee_far" => Some("openai-server".to_string()),
                _ => None,
            };
            let keeper = Arc::new(Keeper::new(HIVE, vec!["flora".into()], Arc::new(hive_of)));
            let sounded = Arc::new(Mutex::new(Vec::new()));
            let heard = sounded.clone();
            let ground = Ground { home: std::env::temp_dir().to_string_lossy().into_owned(), first_model: "flora".into(), mcp_url: None };
            let nest = Nest::new(keeper.clone(), NestConfig::default(), ground, move |tone| heard.lock().unwrap().push(tone));
            Hosting { keeper, nest, sounded }
        }

        async fn thrums(&self, tone: Value) -> bool {
            if self.keeper.hears(&tone, &self.nest) {
                return true;
            }
            match tone["chi"].as_str() {
                Some("prompt") => self.nest.opens(tone).await.unwrap(),
                Some("cancel") => self.nest.cancel(tone).await,
                _ => {}
            }
            false
        }

        async fn sounded(&self, sid: &str, ends: usize) -> Vec<Value> {
            let on_sid = || -> Vec<Value> { self.sounded.lock().unwrap().iter().filter(|t| t["sid"] == sid).cloned().collect() };
            let closed = |tones: &[Value]| tones.iter().filter(|t| t["chi"] == "wilt" || t["chi"] == "error").count();
            tokio::time::timeout(Duration::from_secs(2), async {
                while closed(&on_sid()) < ends {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("{ends} blooms never closed on {sid}: {:?}", on_sid()));
            on_sid()
        }

        async fn has_room(&self, free: u64, total: u64) {
            let wanted = json!({ "freeSlots": free, "totalSlots": total });
            tokio::time::timeout(Duration::from_secs(2), async {
                while self.nest.headroom() != wanted {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("its headroom never became {wanted}: {}", self.nest.headroom()));
        }
    }

    fn bloom(sid: &str, words: &str) -> Value {
        json!({"chi": "prompt", "sid": sid, "modelId": "flora", "content": [{"kind": "text", "text": words}],
               "bid": "bee_far"})
    }

    fn cell(sid: &str, words: &str) -> Value {
        let mut tone = json!({"chi": "prompt", "sid": sid, "modelId": "flora", "bid": "bee_near"});
        if !words.is_empty() {
            tone["text"] = json!(words);
        }
        tone
    }

    fn said(tones: &[Value]) -> String {
        tones.iter().filter(|t| t["chi"] == "unfurl").filter_map(|t| t["text"].as_str()).collect()
    }

    fn ended(tone: &Value) -> String {
        format!("{} {}", tone["chi"].as_str().unwrap(), tone["reason"].as_str().or(tone["code"].as_str()).unwrap())
    }

    #[tokio::test]
    async fn a_bloom_another_hive_opened_is_left_to_the_nest_and_waits() {
        let hosting = Hosting::new();
        assert!(!hosting.thrums(bloom("a", "what flowers today?")).await);
        assert!(!hosting.thrums(json!({"chi": "prompt", "sid": "b", "text": "no bee named"})).await);
        hosting.has_room(0, 1).await;
        assert!(hosting.sounded.lock().unwrap().is_empty(), "both stay open");
    }

    #[tokio::test]
    async fn a_bloom_its_own_hive_opens_with_no_words_is_a_cell_for_its_flower() {
        let hosting = Hosting::new();
        assert!(hosting.thrums(cell("v", "")).await);
        hosting.has_room(1, 1).await;
        assert!(hosting.thrums(cell("v", "")).await);
        hosting.has_room(1, 1).await;
        assert!(hosting.thrums(cell("w", "")).await);
        hosting.has_room(2, 2).await;
    }

    #[tokio::test]
    async fn a_cell_is_shown_the_bloom_that_grows_in_it_and_its_next_words_are_what_grows() {
        let hosting = Hosting::new();
        hosting.thrums(cell("v", "")).await;
        let mut asked = bloom("a", "words");
        asked["systemPrompt"] = json!("be brief");
        asked["graft"] = json!([{"content": [{"kind": "text", "text": "before"}], "grew": [{"kind": "text", "text": "after"}]}]);
        hosting.thrums(asked.clone()).await;

        let carried = hosting.sounded("v", 1).await;
        assert_eq!(said(&carried), "words", "the keeper adds no words");
        assert_eq!(ended(carried.last().unwrap()), "wilt stop");
        let beside = &carried[0]["ext"][HIVE];
        assert_eq!(beside["sid"], "a");
        assert_eq!(beside["flower"], "flora");
        assert_eq!(beside["bid"], "bee_far");
        assert_eq!(beside["hive"], "openai-server");
        assert_eq!(beside["systemPrompt"], "be brief");
        assert_eq!(beside["graft"], asked["graft"]);
        hosting.has_room(0, 1).await;

        hosting.thrums(cell("v", "clover")).await;
        let grown = hosting.sounded("a", 1).await;
        assert_eq!(said(&grown), "clover");
        assert_eq!(ended(grown.last().unwrap()), "wilt stop");
        hosting.has_room(1, 1).await;
    }

    #[tokio::test]
    async fn a_cell_that_opens_with_no_words_again_is_shown_its_bloom_again() {
        let hosting = Hosting::new();
        hosting.thrums(cell("v", "")).await;
        hosting.thrums(bloom("a", "again")).await;
        hosting.sounded("v", 1).await;
        hosting.thrums(cell("v", "")).await;
        let shown = hosting.sounded("v", 2).await;
        assert_eq!(said(&shown), "againagain");
    }

    #[tokio::test]
    async fn words_from_a_cell_with_no_bloom_in_it_break_off() {
        let hosting = Hosting::new();
        assert!(hosting.thrums(cell("new", "to no one")).await);
        assert_eq!(ended(&hosting.sounded("new", 1).await[0]), "error nothing-to-grow");
        hosting.has_room(0, 1).await;

        hosting.thrums(cell("v", "")).await;
        hosting.thrums(bloom("a", "never mind")).await;
        hosting.sounded("v", 1).await;
        hosting.thrums(json!({"chi": "cancel", "sid": "a", "bid": "bee_far"})).await;
        assert_eq!(ended(hosting.sounded("a", 1).await.last().unwrap()), "wilt cancel");
        tokio::time::sleep(Duration::from_millis(20)).await;
        hosting.thrums(cell("v", "too late")).await;
        let after = hosting.sounded("v", 2).await;
        assert_eq!(ended(after.last().unwrap()), "error nothing-to-grow");
        assert_eq!(said(&hosting.sounded("a", 1).await), "", "the late words reach no one");
    }

    #[tokio::test]
    async fn a_cell_that_cancels_its_bloom_leaves_the_nest() {
        let hosting = Hosting::new();
        hosting.thrums(cell("v", "")).await;
        hosting.has_room(1, 1).await;
        assert!(hosting.thrums(json!({"chi": "cancel", "sid": "v", "bid": "bee_near"})).await);
        assert_eq!(ended(&hosting.sounded("v", 1).await[0]), "wilt cancel");
        hosting.has_room(0, 1).await;
        assert!(!hosting.thrums(json!({"chi": "cancel", "sid": "a"})).await, "a cancel of any other bloom is the nest's");
    }

    #[tokio::test]
    async fn a_bloom_whose_cell_left_goes_to_the_next_cell() {
        let hosting = Hosting::new();
        hosting.thrums(cell("v", "")).await;
        hosting.thrums(bloom("a", "still there?")).await;
        hosting.sounded("v", 1).await;
        hosting.thrums(json!({"chi": "cancel", "sid": "v", "bid": "bee_near"})).await;
        hosting.thrums(cell("w", "")).await;
        assert_eq!(said(&hosting.sounded("w", 1).await), "still there?");
    }

    #[tokio::test]
    async fn a_stilled_cell_leaves_and_its_sid_can_be_a_cell_again() {
        let hosting = Hosting::new();
        hosting.thrums(cell("v", "")).await;
        hosting.has_room(1, 1).await;
        hosting.nest.humd_went_away();
        hosting.has_room(0, 1).await;
        tokio::time::sleep(Duration::from_millis(20)).await;
        hosting.thrums(cell("v", "")).await;
        hosting.has_room(1, 1).await;
    }

    #[tokio::test]
    async fn a_cell_for_a_flower_the_keeper_does_not_keep_is_refused() {
        let hosting = Hosting::new();
        let mut tone = cell("v", "");
        tone["modelId"] = json!("nettle");
        assert!(hosting.thrums(tone).await);
        assert_eq!(ended(&hosting.sounded("v", 1).await[0]), "error no-flower");
        hosting.has_room(0, 1).await;
    }

    #[test]
    fn words_are_the_text_petals_or_the_text() {
        assert_eq!(words_of(&bloom("a", "petal")), "petal");
        assert_eq!(words_of(&cell("v", "text")), "text");
        assert_eq!(words_of(&cell("v", "")), "");
    }
}
