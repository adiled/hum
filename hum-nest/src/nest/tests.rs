use super::*;
use std::time::Duration;
use tokio::sync::{oneshot, Mutex};

#[derive(Clone, Default)]
struct Heard(Arc<std::sync::Mutex<Vec<Value>>>);

impl Heard {
    fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    fn said(&self, sid: &str) -> String {
        self.all().iter().filter(|t| t["chi"] == "unfurl" && t["sid"] == sid).filter_map(|t| t["text"].as_str()).collect()
    }

    fn ended(&self, sid: &str) -> Vec<String> {
        self.all().iter().filter(|t| t["sid"] == sid && (t["chi"] == "wilt" || t["chi"] == "error"))
            .map(|t| format!("{} {}", t["chi"].as_str().unwrap(), t["reason"].as_str().or(t["code"].as_str()).unwrap()))
            .collect()
    }

    fn room(&self) -> Value {
        self.all().iter().rev().find(|t| t["chi"] == "pulse").map(|t| t["headroom"].clone()).unwrap_or(Value::Null)
    }
}

struct Living {
    stilled: CancellationToken,
    fed: std::sync::Mutex<mpsc::Receiver<Value>>,
    says: std::sync::Mutex<Option<mpsc::Sender<Value>>>,
    leaves: std::sync::Mutex<Option<oneshot::Sender<i32>>>,
}

impl Living {
    fn cell(model: &str, open: bool, ephemeral: bool) -> (Arc<Living>, Cell) {
        let (feed, fed) = mpsc::channel(8);
        let (says, mmm) = mpsc::channel(8);
        let (leaves, emerged) = oneshot::channel();
        let silence = CancellationToken::new();
        let living = Arc::new(Living {
            stilled: silence.clone(),
            fed: std::sync::Mutex::new(fed),
            says: std::sync::Mutex::new(Some(says)),
            leaves: std::sync::Mutex::new(Some(leaves)),
        });
        (living, Cell { model: model.into(), open, feed, mmm: Arc::new(Mutex::new(mmm)), emerged, ephemeral, silence })
    }

    fn fed(&self) -> Vec<String> {
        let mut fed = self.fed.lock().unwrap();
        std::iter::from_fn(|| fed.try_recv().ok())
            .map(|tone| tone.get("text").and_then(Value::as_str).unwrap_or_else(|| tone["chi"].as_str().unwrap_or("")).to_string())
            .collect()
    }

    async fn says(&self, tone: Value) {
        let says = self.says.lock().unwrap().clone().expect("it has not left");
        says.send(tone).await.unwrap();
    }

    async fn grows(&self, words: &str) {
        self.says(json!({ "chi": "unfurl", "petal": 0, "kind": "text", "text": words })).await;
        self.says(json!({ "chi": "wilt", "reason": "stop" })).await;
    }

    fn leaves(&self) {
        self.leaves_with(0);
    }

    fn leaves_with(&self, exit_code: i32) {
        self.says.lock().unwrap().take();
        let _ = self.leaves.lock().unwrap().take().expect("it leaves once").send(exit_code);
    }
}

struct Fake {
    ephemeral: bool,
    raises: bool,
    raising: Duration,
    raised: std::sync::Mutex<Vec<Arc<Living>>>,
}

impl Default for Fake {
    fn default() -> Fake {
        Fake { ephemeral: false, raises: true, raising: Duration::ZERO, raised: Default::default() }
    }
}

#[async_trait::async_trait]
impl Nurse for Fake {
    fn ephemeral(&self) -> bool { self.ephemeral }
    fn raises(&self) -> bool { self.raises }
    fn grows_on(&self) -> bool { true }

    async fn raise(&self, egg: Egg) -> Result<Cell> {
        tokio::time::sleep(self.raising).await;
        let (living, cell) = Living::cell(&egg.model_id, false, self.ephemeral);
        self.raised.lock().unwrap().push(living);
        Ok(cell)
    }
}

struct Hosted {
    nurse: Arc<Fake>,
    heard: Heard,
    nest: Nest,
}

impl Hosted {
    fn new(nurse: Fake) -> Self {
        Self::holding(nurse, NestConfig::default().max_cells)
    }

    fn raising_none() -> Self {
        Self::new(Fake { raises: false, ..Fake::default() })
    }

    fn holding(nurse: Fake, max_cells: usize) -> Self {
        let nurse = Arc::new(nurse);
        let heard = Heard::default();
        let limits = NestConfig { max_cells, ..NestConfig::default() };
        let ground = Ground { home: std::env::temp_dir().to_string_lossy().into_owned(), first_model: "m".into() };
        let sounded = heard.clone();
        let nest = Nest::new(nurse.clone(), limits, ground, move |tone| sounded.0.lock().unwrap().push(tone));
        Self { nurse, heard, nest }
    }

    fn prompt(&self, text: &str) -> impl std::future::Future<Output = Result<()>> + 'static {
        self.tone(json!({ "chi": "prompt", "sid": "s", "text": text }))
    }

    fn tone(&self, tone: Value) -> impl std::future::Future<Output = Result<()>> + 'static {
        let nest = self.nest.clone();
        async move { nest.opens(tone).await }
    }

    async fn opens(&self, sid: &str, text: &str) {
        self.tone(json!({ "chi": "prompt", "sid": sid, "text": text })).await.unwrap();
    }

    async fn cancels(&self, sid: &str) {
        self.nest.cancel(json!({ "chi": "cancel", "sid": sid })).await;
    }

    fn raised(&self) -> Vec<Arc<Living>> {
        self.nurse.raised.lock().unwrap().clone()
    }

    fn open_cell(&self, model: &str) -> Arc<Living> {
        let (living, cell) = Living::cell(model, true, false);
        self.nest.be(cell);
        living
    }

    fn cell_of(&self, sid: &str) -> Option<u64> {
        self.nest.0.held.lock().of_sid.get(sid).copied()
    }

    fn waiting(&self) -> Vec<String> {
        self.nest.0.held.lock().waiting.iter().map(|open| open.sid.clone()).collect()
    }

    fn wilted(&self, sid: &str) -> bool {
        self.nest.0.held.lock().cell_of(sid).expect("a live cell").1.wilted
    }
}

async fn until(what: &str, mut holds: impl FnMut() -> bool) {
    let waited = tokio::time::timeout(Duration::from_secs(2), async {
        while !holds() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(waited.is_ok(), "never: {what}");
}

#[tokio::test]
async fn a_cell_outliving_its_wall_clock_is_evicted() {
    let nest = Hosted::new(Fake::default());
    nest.opens("a", "one").await;
    let id = nest.cell_of("a").unwrap();
    let stilled = nest.raised()[0].stilled.clone();
    assert!(nest.nest.outlived(id, stilled.clone(), Duration::from_millis(10)).await);
    assert!(stilled.is_cancelled(), "the outlived cell is stilled");
    assert!(nest.cell_of("a").is_none());
    assert_eq!(nest.heard.all().last().unwrap()["kind"], "cell-evicted");
}

#[tokio::test]
async fn a_cell_past_its_wall_clock_still_closes_its_bloom() {
    let nest = Hosted::new(Fake::default());
    nest.opens("a", "one").await;
    let id = nest.cell_of("a").unwrap();
    let cell = nest.raised()[0].clone();
    assert!(nest.nest.outlived(id, cell.stilled.clone(), Duration::from_millis(10)).await);
    cell.says(json!({ "chi": "wilt", "reason": "cancel" })).await;
    until("the bloom wilts", || !nest.heard.ended("a").is_empty()).await;
    cell.leaves();
    until("the cell is gone", || nest.nest.0.held.lock().leaving.is_empty()).await;
    assert_eq!(nest.heard.ended("a"), ["wilt cancel"], "its own wilt closes the bloom, and once");
}

#[tokio::test]
async fn a_bloom_whose_cell_was_let_go_wilts_when_the_cell_leaves() {
    let nest = Hosted::new(Fake::default());
    nest.opens("a", "one").await;
    let id = nest.cell_of("a").unwrap();
    let cell = nest.raised()[0].clone();
    assert!(nest.nest.outlived(id, cell.stilled.clone(), Duration::from_millis(10)).await);
    cell.leaves_with(1);
    until("the bloom wilts", || !nest.heard.ended("a").is_empty()).await;
    assert_eq!(nest.heard.ended("a"), ["wilt error"]);
}

#[tokio::test]
async fn a_wall_clock_leaves_the_cell_raised_after_its_own() {
    let nest = Hosted::new(Fake { ephemeral: true, ..Fake::default() });
    nest.opens("a", "one").await;
    let id = nest.cell_of("a").unwrap();
    let first = nest.raised()[0].stilled.clone();
    let watched = nest.nest.clone();
    let wall = tokio::spawn(async move { watched.outlived(id, first, Duration::from_millis(50)).await });
    nest.opens("a", "two").await;
    assert!(!wall.await.unwrap());
    assert!(!nest.raised()[1].stilled.is_cancelled());
    assert!(nest.cell_of("a").is_some_and(|next| next != id));
}

#[tokio::test]
async fn an_old_cells_exit_leaves_the_cell_raised_after_it() {
    let nest = Hosted::new(Fake { ephemeral: true, ..Fake::default() });
    nest.opens("a", "one").await;
    nest.opens("a", "two").await;
    let next = nest.cell_of("a").unwrap();
    nest.raised()[0].leaves_with(137);
    until("the old cell is gone", || nest.nest.0.held.lock().leaving.is_empty()).await;
    assert!(nest.heard.ended("a").is_empty(), "the old cell's leaving closes no bloom of the sid its successor holds");
    assert!(!nest.raised()[1].stilled.is_cancelled(), "the old cell's exit leaves its successor alive");
    assert_eq!(nest.cell_of("a"), Some(next));
}

#[tokio::test]
async fn a_cell_reaching_a_tendril_is_not_idle() {
    let nest = Hosted::new(Fake::default());
    nest.opens("a", "build it").await;
    let id = nest.cell_of("a").unwrap();
    let cell = nest.raised()[0].clone();
    let idle = |nest: &Hosted| nest.nest.0.held.lock().cells.get(&id).unwrap().idle(u64::MAX, 1);
    assert!(idle(&nest), "a cell nothing touched for its idle span is idle");
    cell.says(json!({ "chi": "tendril-reach", "callId": "c1", "name": "bash", "args": {} })).await;
    until("the reach is heard", || !idle(&nest)).await;
    nest.nest.feeds("a", json!({ "chi": "tendril-result", "sid": "a", "callId": "c1", "output": "ok" })).await;
    assert!(idle(&nest), "its tendril came back");
    cell.says(json!({ "chi": "tendril-reach", "callId": "c2", "name": "bash", "args": {} })).await;
    until("the second reach is heard", || !idle(&nest)).await;
    cell.says(json!({ "chi": "wilt", "reason": "stop" })).await;
    until("the bloom wilts", || nest.wilted("a")).await;
    assert!(!idle(&nest), "a tendril still out outlives the bloom that reached it");
    nest.nest.feeds("a", json!({ "chi": "tendril-result", "sid": "a", "callId": "c2", "output": "done" })).await;
    assert!(idle(&nest), "and the cell may idle once it comes back");
}

#[tokio::test]
async fn what_a_tendril_carries_on_its_way_reaches_its_cell_and_the_cell_still_waits() {
    let nest = Hosted::new(Fake::default());
    nest.opens("a", "build it").await;
    let id = nest.cell_of("a").unwrap();
    let cell = nest.raised()[0].clone();
    let idle = |nest: &Hosted| nest.nest.0.held.lock().cells.get(&id).unwrap().idle(u64::MAX, 1);
    cell.says(json!({ "chi": "tendril-reach", "callId": "c1", "name": "bash", "args": {} })).await;
    until("the reach is heard", || !idle(&nest)).await;
    nest.nest.feeds("a", json!({ "chi": "tendril-meta", "sid": "a", "callId": "c1", "output": "step 1" })).await;
    assert!(!idle(&nest), "a tendril on its way is still out");
    assert_eq!(cell.fed(), ["build it", "tendril-meta"]);
    cell.says(json!({ "chi": "cancel", "callId": "c1" })).await;
    until("the cell's cancel goes out", || nest.heard.all().iter().any(|t| t["chi"] == "cancel")).await;
    let stop = nest.heard.all().into_iter().find(|t| t["chi"] == "cancel").unwrap();
    assert_eq!((stop["sid"].clone(), stop["callId"].clone()), (json!("a"), json!("c1")), "it goes out under its sid, for its tendril");
}

#[tokio::test]
async fn a_cancel_forgets_the_tendrils_its_bloom_reached() {
    let nest = Hosted::new(Fake::default());
    nest.opens("a", "build it").await;
    let id = nest.cell_of("a").unwrap();
    let cell = nest.raised()[0].clone();
    let idle = |nest: &Hosted| nest.nest.0.held.lock().cells.get(&id).unwrap().idle(u64::MAX, 1);
    cell.says(json!({ "chi": "tendril-reach", "callId": "c1", "name": "bash", "args": {} })).await;
    until("the reach is heard", || !idle(&nest)).await;
    nest.cancels("a").await;
    assert!(idle(&nest), "a cancelled bloom waits on nothing it reached for");
}

#[tokio::test]
async fn an_open_cell_that_empties_waits_on_no_tendril() {
    let nest = Hosted::raising_none();
    let cell = nest.open_cell("m");
    nest.opens("a", "build it").await;
    let id = nest.nest.0.held.lock().cells.keys().copied().next().unwrap();
    let idle = |nest: &Hosted| nest.nest.0.held.lock().cells.get(&id).unwrap().idle(u64::MAX, 1);
    cell.says(json!({ "chi": "tendril-reach", "callId": "c1", "name": "bash", "args": {} })).await;
    until("the reach is heard", || !idle(&nest)).await;
    cell.says(json!({ "chi": "wilt", "reason": "stop" })).await;
    until("the cell is empty", || nest.cell_of("a").is_none()).await;
    assert!(idle(&nest), "no result can find a cell that holds no sid");
}

#[tokio::test]
async fn a_live_cell_is_fed_its_sigils_next_prompt() {
    let nest = Hosted::new(Fake::default());
    nest.prompt("one").await.unwrap();
    nest.prompt("two").await.unwrap();
    let raised = nest.raised();
    assert_eq!(raised.len(), 1);
    assert_eq!(raised[0].fed(), ["one", "two"]);
}

#[tokio::test]
async fn an_ephemeral_nurses_cell_grows_one_prompt() {
    let nest = Hosted::new(Fake { ephemeral: true, ..Fake::default() });
    nest.prompt("one").await.unwrap();
    nest.prompt("two").await.unwrap();
    let raised = nest.raised();
    assert_eq!(raised.len(), 2, "each prompt raises its own cell");
    assert!(raised[0].stilled.is_cancelled());
    assert_eq!(raised[0].fed(), ["one"]);
    assert_eq!(raised[1].fed(), ["two"]);
}

#[tokio::test]
async fn two_prompts_on_one_sid_raise_one_cell() {
    let nest = Hosted::new(Fake { raising: Duration::from_millis(50), ..Fake::default() });
    let one = tokio::spawn(nest.prompt("one"));
    let two = tokio::spawn(nest.prompt("two"));
    one.await.unwrap().unwrap();
    two.await.unwrap().unwrap();
    let raised = nest.raised();
    assert_eq!(raised.len(), 1, "the second prompt waits for the cell the first raises");
    assert!(!raised[0].stilled.is_cancelled());
    let mut fed = raised[0].fed();
    fed.sort();
    assert_eq!(fed, ["one", "two"]);
}

#[tokio::test]
async fn a_cell_that_grew_on_from_its_graft_is_fed_the_next_prompt() {
    let nest = Hosted::new(Fake::default());
    let bloom = json!({
        "content": [{ "kind": "text", "text": "start the build" }],
        "grew": [{ "kind": "tendril", "callId": "c", "name": "check" }, { "kind": "grasp", "callId": "c", "result": "done" }],
    });
    nest.tone(json!({ "chi": "prompt", "sid": "s", "graft": [bloom] })).await.unwrap();
    nest.raised()[0].says(json!({ "chi": "wilt", "reason": "stop" })).await;
    until("the cell wilts its bloom", || nest.wilted("s")).await;
    nest.tone(json!({ "chi": "prompt", "sid": "s", "text": "and now?", "graft": [bloom] })).await.unwrap();
    let raised = nest.raised();
    assert_eq!(raised.len(), 1, "the bloom it grew on is the graft's last, so the next prompt is its");
    assert_eq!(raised[0].fed(), ["prompt", "and now?"]);
}

#[tokio::test]
async fn a_cancel_is_fed_to_the_cell_and_leaves_it_living() {
    let nest = Hosted::new(Fake::default());
    nest.prompt("one").await.unwrap();
    nest.cancels("s").await;
    nest.prompt("two").await.unwrap();
    let raised = nest.raised();
    assert_eq!(raised.len(), 1, "the cell that stopped its bloom grows the sid's next");
    assert!(!raised[0].stilled.is_cancelled(), "a cancel closes the bloom, not the cell");
    assert_eq!(raised[0].fed(), ["one", "cancel", "two"]);
    assert!(nest.heard.ended("s").is_empty(), "the cell closes its own bloom");
}

#[tokio::test]
async fn a_cancel_reaches_the_cell_still_being_raised() {
    let nest = Hosted::new(Fake { raising: Duration::from_millis(50), ..Fake::default() });
    let opening = tokio::spawn(nest.prompt("one"));
    tokio::time::sleep(Duration::from_millis(10)).await;
    nest.cancels("s").await;
    opening.await.unwrap().unwrap();
    let raised = nest.raised();
    assert_eq!(raised.len(), 1);
    assert_eq!(raised[0].fed(), ["one", "cancel"], "the cancel waited for the cell and reached it");
    assert!(!raised[0].stilled.is_cancelled());
}

#[tokio::test]
async fn a_cell_kept_for_its_sid_holds_no_other_sids_bloom() {
    let nest = Hosted::holding(Fake::default(), 1);
    nest.opens("a", "one").await;
    nest.raised()[0].grows("done").await;
    until("a's bloom wilts", || nest.wilted("a")).await;
    nest.opens("b", "two").await;
    assert_eq!(nest.raised().len(), 2, "b's bloom gets a cell of its own");
    assert_eq!(nest.raised()[0].fed(), ["one"]);
}

#[tokio::test]
async fn a_sigils_gate_is_forgotten_once_none_waits_on_it() {
    let gates = Gates::default();
    let held = gates.of("a");
    drop(gates.of("b"));
    let again = gates.of("a");
    assert!(Arc::ptr_eq(&held, &again));
    assert_eq!(gates.0.lock().len(), 1, "b's gate went with its last holder");
}

#[tokio::test]
async fn a_full_nest_evicts_a_cell_that_grows_nothing() {
    let nest = Hosted::holding(Fake::default(), 2);
    nest.opens("a", "one").await;
    nest.opens("b", "two").await;
    nest.raised()[0].grows("done").await;
    until("a's bloom wilts", || nest.wilted("a")).await;
    nest.opens("c", "three").await;
    let raised = nest.raised();
    assert_eq!(raised.len(), 3);
    assert!(raised[0].stilled.is_cancelled(), "the cell that grew its bloom made room");
    assert!(!raised[1].stilled.is_cancelled(), "the cell still growing is left to it");
    assert!(nest.waiting().is_empty());
}

#[tokio::test]
async fn a_bloom_waits_while_every_cell_is_growing_and_grows_when_one_is_done() {
    let nest = Hosted::holding(Fake::default(), 1);
    nest.opens("a", "one").await;
    nest.opens("b", "two").await;
    assert_eq!(nest.raised().len(), 1, "no cell is stilled mid-bloom to make room");
    assert_eq!(nest.waiting(), ["b"]);
    assert!(!nest.raised()[0].stilled.is_cancelled());
    assert_eq!(nest.heard.room()["freeSlots"], 0);

    nest.raised()[0].grows("done").await;
    until("b's bloom gets a cell", || nest.raised().len() == 2).await;
    assert!(nest.waiting().is_empty());
    assert_eq!(nest.raised()[1].fed(), ["two"]);
    assert_eq!(nest.heard.said("a"), "done");
}

#[tokio::test]
async fn a_waiting_bloom_grows_when_a_cell_leaves() {
    let nest = Hosted::holding(Fake::default(), 1);
    nest.opens("a", "one").await;
    nest.opens("b", "two").await;
    nest.raised()[0].leaves();
    until("b's bloom gets a cell", || nest.raised().len() == 2).await;
    assert_eq!(nest.heard.ended("a"), ["wilt stop"]);
    assert_eq!(nest.raised()[1].fed(), ["two"]);
}

#[tokio::test]
async fn a_cancel_closes_a_bloom_that_waits() {
    let nest = Hosted::holding(Fake::default(), 1);
    nest.opens("a", "one").await;
    nest.opens("b", "two").await;
    nest.cancels("b").await;
    assert!(nest.waiting().is_empty());
    assert_eq!(nest.heard.ended("b"), ["wilt cancel"]);
    assert!(!nest.raised()[0].stilled.is_cancelled());
}

#[tokio::test]
async fn a_nest_that_raises_none_keeps_a_bloom_waiting_for_a_cell() {
    let nest = Hosted::raising_none();
    nest.opens("a", "what flowers today?").await;
    assert_eq!(nest.waiting(), ["a"]);
    assert!(nest.raised().is_empty());
    assert!(nest.heard.ended("a").is_empty(), "the bloom stays open");

    let cell = nest.open_cell("m");
    until("the cell takes up the bloom", || nest.waiting().is_empty()).await;
    until("the cell is fed", || !cell.fed.lock().unwrap().is_empty()).await;
    assert_eq!(cell.fed(), ["what flowers today?"]);

    cell.grows("clover").await;
    until("the bloom wilts", || !nest.heard.ended("a").is_empty()).await;
    assert_eq!(nest.heard.said("a"), "clover");
    assert_eq!(nest.heard.ended("a"), ["wilt stop"]);
    assert!(!cell.stilled.is_cancelled(), "the cell is empty again, and not stilled");
}

#[tokio::test]
async fn a_bloom_opens_into_an_empty_cell_that_was_there_first() {
    let nest = Hosted::raising_none();
    let cell = nest.open_cell("m");
    assert_eq!(nest.heard.room(), json!({ "freeSlots": 1, "totalSlots": 1 }));
    nest.opens("a", "hello").await;
    assert_eq!(cell.fed(), ["hello"]);
    assert_eq!(nest.heard.room(), json!({ "freeSlots": 0, "totalSlots": 1 }));
    cell.grows("hi").await;
    until("the cell is empty", || nest.heard.room()["freeSlots"] == 1).await;
}

#[tokio::test]
async fn first_opened_is_first_grown() {
    let nest = Hosted::raising_none();
    nest.opens("a", "first").await;
    nest.opens("b", "second").await;
    let cell = nest.open_cell("m");
    until("the first bloom is taken up", || nest.waiting() == ["b"]).await;
    cell.grows("one").await;
    until("the second bloom is taken up", || nest.waiting().is_empty()).await;
    cell.grows("two").await;
    until("both wilt", || !nest.heard.ended("b").is_empty()).await;
    assert_eq!(cell.fed(), ["first", "second"]);
    assert_eq!(nest.heard.said("a"), "one");
    assert_eq!(nest.heard.said("b"), "two");
}

#[tokio::test]
async fn two_cells_each_hold_their_own_bloom() {
    let nest = Hosted::raising_none();
    let one = nest.open_cell("m");
    let two = nest.open_cell("m");
    nest.opens("a", "for the first").await;
    nest.opens("b", "for the second").await;
    assert_eq!(one.fed(), ["for the first"]);
    assert_eq!(two.fed(), ["for the second"]);
    two.grows("second's").await;
    one.grows("first's").await;
    until("both wilt", || !nest.heard.ended("a").is_empty() && !nest.heard.ended("b").is_empty()).await;
    assert_eq!(nest.heard.said("a"), "first's");
    assert_eq!(nest.heard.said("b"), "second's");
}

#[tokio::test]
async fn a_bloom_grows_only_in_a_cell_of_its_model() {
    let nest = Hosted::raising_none();
    let clover = nest.open_cell("clover");
    nest.tone(json!({ "chi": "prompt", "sid": "a", "modelId": "thyme", "text": "for thyme" })).await.unwrap();
    assert_eq!(nest.waiting(), ["a"]);
    assert!(clover.fed().is_empty());
    let thyme = nest.open_cell("thyme");
    until("thyme's cell takes it up", || nest.waiting().is_empty()).await;
    until("thyme's cell is fed", || !thyme.fed.lock().unwrap().is_empty()).await;
    assert_eq!(thyme.fed(), ["for thyme"]);
}

#[tokio::test]
async fn blooms_of_one_sid_grow_one_after_another() {
    let nest = Hosted::raising_none();
    let one = nest.open_cell("m");
    let two = nest.open_cell("m");
    nest.opens("a", "first").await;
    nest.opens("a", "then").await;
    assert_eq!(nest.waiting(), ["a"], "its second bloom waits though a cell is empty");
    assert!(two.fed().is_empty());
    one.grows("one").await;
    until("the second is taken up", || nest.waiting().is_empty()).await;
}

#[tokio::test]
async fn a_cancel_closes_the_bloom_in_an_open_cell_and_leaves_the_cell_empty() {
    let nest = Hosted::raising_none();
    let cell = nest.open_cell("m");
    nest.opens("a", "never mind").await;
    nest.cancels("a").await;
    assert_eq!(nest.heard.ended("a"), ["wilt cancel"]);
    assert!(!cell.stilled.is_cancelled(), "a cancel empties an open cell and does not still it");
    assert_eq!(cell.fed(), ["never mind", "cancel"]);

    cell.grows("too late").await;
    nest.opens("b", "next").await;
    until("the cell is fed the next bloom", || !cell.fed.lock().unwrap().is_empty()).await;
    assert_eq!(nest.heard.said("a"), "", "what it grew for the closed bloom reaches no one");
    assert_eq!(nest.heard.ended("a"), ["wilt cancel"]);
}

#[tokio::test]
async fn a_bloom_whose_open_cell_left_before_it_unfurled_goes_to_the_next_cell() {
    let nest = Hosted::raising_none();
    let gone = nest.open_cell("m");
    nest.opens("a", "anyone?").await;
    nest.opens("b", "later").await;
    gone.leaves();
    until("the bloom is back at the front", || nest.waiting() == ["a", "b"]).await;
    assert!(nest.heard.ended("a").is_empty());
    assert_eq!(nest.heard.room(), json!({ "freeSlots": 0, "totalSlots": 1 }));

    let next = nest.open_cell("m");
    until("the next cell is fed", || !next.fed.lock().unwrap().is_empty()).await;
    assert_eq!(next.fed(), ["anyone?"]);
}

#[tokio::test]
async fn a_bloom_whose_open_cell_left_mid_growth_breaks_off() {
    let nest = Hosted::raising_none();
    let gone = nest.open_cell("m");
    nest.opens("a", "anyone?").await;
    gone.says(json!({ "chi": "unfurl", "petal": 0, "kind": "text", "text": "well" })).await;
    until("it unfurls", || nest.heard.said("a") == "well").await;
    gone.leaves_with(1);
    until("the bloom wilts", || !nest.heard.ended("a").is_empty()).await;
    assert_eq!(nest.heard.ended("a"), ["wilt error"]);
    assert!(nest.waiting().is_empty());
}

#[tokio::test]
async fn a_bloom_takes_an_empty_cell_before_one_is_raised() {
    let nest = Hosted::new(Fake::default());
    let cell = nest.open_cell("m");
    nest.opens("a", "one").await;
    nest.opens("b", "two").await;
    assert_eq!(cell.fed(), ["one"]);
    assert_eq!(nest.raised().len(), 1);
    assert_eq!(nest.raised()[0].fed(), ["two"]);
}

#[tokio::test]
async fn when_humd_goes_away_every_cell_is_stilled_and_no_bloom_waits() {
    let nest = Hosted::holding(Fake::default(), 1);
    let open = nest.open_cell("other");
    nest.opens("a", "one").await;
    nest.opens("b", "two").await;
    nest.nest.humd_went_away();
    assert!(nest.raised()[0].stilled.is_cancelled());
    assert!(open.stilled.is_cancelled());
    assert!(nest.waiting().is_empty());
}
