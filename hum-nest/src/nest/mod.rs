use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use anyhow::Result;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{trace, warn};

use crate::{Cell, Egg, NestConfig, Nurse};

mod bounded;
#[cfg(test)]
mod tests;

#[derive(Default)]
struct Gates(parking_lot::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>);

impl Gates {
    fn of(&self, sid: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut gates = self.0.lock();
        gates.retain(|_, gate| Arc::strong_count(gate) > 1);
        gates.entry(sid.to_string()).or_default().clone()
    }
}

static CELLS: AtomicU64 = AtomicU64::new(0);

const TOOK_UP_A_BLOOM: &str = "cell-spawned";

struct Kept {
    model: String,
    open: bool,
    ephemeral: bool,
    feed: mpsc::Sender<Value>,
    silence: CancellationToken,
    sid: Option<String>,
    bloom: Option<Open>,
    unfurled: bool,
    wilted: bool,
    last_touched: u64,
    reaching: HashSet<String>,
    emptied: u64,
    grown: u64,
    grows: String,
}

impl Kept {
    fn idle(&self, now: u64, idle_ms: u64) -> bool {
        self.reaching.is_empty() && now.saturating_sub(self.last_touched) >= idle_ms
    }
}

impl Drop for Kept {
    fn drop(&mut self) { self.silence.cancel(); }
}

#[derive(Clone)]
struct Open {
    sid: String,
    model: String,
    tone: Value,
}

struct Shape {
    body: thrum_core::PromptBody,
    grafted: u64,
    grows: String,
    worded: bool,
}

impl Shape {
    fn of(tone: &Value) -> Shape {
        let body: thrum_core::PromptBody = serde_json::from_value(tone.clone()).unwrap_or_default();
        let grafted = body.graft.as_ref().map_or(0, Vec::len) as u64;
        let grows = json!({ "trellis": body.trellis, "sepal": body.sepal }).to_string();
        let worded = body.content.as_ref().is_some_and(|c| !c.is_empty()) || body.text.as_ref().is_some_and(|t| !t.is_empty());
        Shape { body, grafted, grows, worded }
    }

    fn blooms_before(&self) -> u64 {
        if self.worded { self.grafted } else { self.grafted.saturating_sub(1) }
    }
}

enum Way {
    Fed(mpsc::Sender<Value>),
    Raise,
    Waits,
}

enum Said {
    Gone,
    Unheard,
    For { sid: String, emptied: bool },
}

#[derive(Default)]
struct Held {
    cells: HashMap<u64, Kept>,
    leaving: HashMap<u64, Kept>,
    of_sid: HashMap<String, u64>,
    raising: usize,
    emptied: u64,
    waiting: VecDeque<Open>,
}

impl Held {
    fn cell_of(&self, sid: &str) -> Option<(u64, &Kept)> {
        let id = *self.of_sid.get(sid)?;
        Some((id, self.cells.get(&id)?))
    }

    fn empty_for(&self, model: &str) -> Option<u64> {
        self.cells.iter()
            .filter(|(_, cell)| cell.sid.is_none() && cell.model == model)
            .min_by_key(|(_, cell)| cell.emptied)
            .map(|(id, _)| *id)
    }

    fn empty(&self) -> usize {
        self.cells.values().filter(|cell| cell.sid.is_none()).count()
    }

    fn open(&self) -> usize {
        self.cells.values().filter(|cell| cell.open).count()
    }

    fn not_open(&self) -> usize {
        self.cells.len() - self.open()
    }

    fn longest_wilted(&self) -> Option<u64> {
        self.cells.iter()
            .filter(|(_, cell)| !cell.open && cell.wilted)
            .min_by_key(|(_, cell)| cell.last_touched)
            .map(|(id, _)| *id)
    }

    fn takes_in(&mut self, id: u64, open: &Open, shape: &Shape) -> Option<mpsc::Sender<Value>> {
        let cell = self.cells.get_mut(&id)?;
        cell.sid = Some(open.sid.clone());
        cell.bloom = cell.open.then(|| open.clone());
        cell.unfurled = false;
        cell.wilted = false;
        cell.last_touched = now_ms();
        cell.reaching.clear();
        cell.grown = shape.blooms_before();
        cell.grows = shape.grows.clone();
        self.of_sid.insert(open.sid.clone(), id);
        Some(cell.feed.clone())
    }

    fn empties(&mut self, id: u64) -> Option<Open> {
        let cell = self.cells.get_mut(&id)?;
        let sid = cell.sid.take()?;
        cell.wilted = true;
        cell.reaching.clear();
        self.emptied += 1;
        cell.emptied = self.emptied;
        let bloom = cell.bloom.take();
        self.of_sid.remove(&sid);
        bloom
    }

    fn removes(&mut self, id: u64) -> Option<Kept> {
        let cell = self.cells.remove(&id)?;
        if let Some(sid) = &cell.sid
            && self.of_sid.get(sid) == Some(&id)
        {
            self.of_sid.remove(sid);
        }
        Some(cell)
    }

    fn lets_go(&mut self, id: u64) -> bool {
        let Some(cell) = self.removes(id) else { return false };
        cell.silence.cancel();
        self.leaving.insert(id, cell);
        true
    }

    fn said(&mut self, id: u64, chi: &str, call_id: Option<&str>) -> Said {
        let kept = self.cells.contains_key(&id);
        let Some(cell) = self.cells.get_mut(&id).or_else(|| self.leaving.get_mut(&id)) else { return Said::Gone };
        cell.last_touched = now_ms();
        let Some(sid) = cell.sid.clone() else { return Said::Unheard };
        let closes = chi == "wilt" || chi == "error";
        cell.unfurled = true;
        if chi == "tendril-reach"
            && let Some(call_id) = call_id
        {
            cell.reaching.insert(call_id.to_owned());
        }
        if chi == "wilt" {
            cell.grown += 1;
        }
        if closes {
            cell.wilted = true;
        }
        let open = cell.open;
        if !kept {
            return if self.of_sid.contains_key(&sid) { Said::Unheard } else { Said::For { sid, emptied: false } };
        }
        let emptied = closes && open;
        if emptied {
            self.empties(id);
        }
        Said::For { sid, emptied }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Ground {
    pub home: String,
    pub first_model: String,
}

struct Whole {
    nurse: Arc<dyn Nurse>,
    sounds: Arc<dyn Fn(Value) + Send + Sync>,
    limits: NestConfig,
    ground: Ground,
    gates: Gates,
    held: parking_lot::Mutex<Held>,
}

#[derive(Clone)]
pub struct Nest(Arc<Whole>);

impl Nest {
    pub fn new(nurse: Arc<dyn Nurse>, limits: NestConfig, ground: Ground, sounds: impl Fn(Value) + Send + Sync + 'static) -> Nest {
        Nest(Arc::new(Whole { nurse, sounds: Arc::new(sounds), limits, ground, gates: Gates::default(), held: parking_lot::Mutex::new(Held::default()) }))
    }

    pub fn headroom(&self) -> Value {
        self.room(&self.0.held.lock())
    }

    pub fn sound(&self, tone: Value) {
        (self.0.sounds)(tone);
    }

    fn room(&self, held: &Held) -> Value {
        self.0.limits.headroom(self.0.nurse.raises(), held.not_open() + held.raising, held.open(), held.empty())
    }

    fn pulse(&self, held: &Held, kind: &str) {
        metrics::gauge!("hum_cell_count").set((held.cells.len() + held.raising) as f64);
        self.sound(json!({ "chi": "pulse", "kind": kind, "headroom": self.room(held) }));
    }

    pub async fn opens(&self, tone: Value) -> Result<()> {
        let sid = tone.get("sid").and_then(Value::as_str).unwrap_or("").to_string();
        if sid.is_empty() { anyhow::bail!("prompt.no-sid"); }
        let shape = Shape::of(&tone);
        if !shape.worded {
            let refusal = if shape.grafted == 0 {
                Some(("empty-prompt", "a prompt with no words grows on from its graft, and this one carries none"))
            } else if !self.0.nurse.grows_on() {
                Some(("cannot-grow-on", "this nurse grows a bloom only from new words, and cannot grow one on from its graft"))
            } else {
                None
            };
            if let Some((code, message)) = refusal {
                self.sound(json!({ "chi": "error", "sid": sid, "code": code, "message": message }));
                return Ok(());
            }
        }
        let model = shape.body.model_id.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| self.0.ground.first_model.clone());
        self.grow(Open { sid, model, tone }, false).await
    }

    async fn grow(&self, open: Open, waited: bool) -> Result<()> {
        let shape = Shape::of(&open.tone);
        let gate = self.0.gates.of(&open.sid);
        let _turn = gate.lock().await;
        let way = {
            let mut held = self.0.held.lock();
            let behind_its_own = !waited && held.waiting.iter().any(|w| w.sid == open.sid);
            let way = if behind_its_own { Way::Waits } else { self.place(&mut held, &open, &shape) };
            if matches!(way, Way::Waits) {
                if waited { held.waiting.push_front(open.clone()) } else { held.waiting.push_back(open.clone()) }
            }
            way
        };
        match way {
            Way::Fed(feed) => {
                feed.send(open.tone).await.map_err(|e| anyhow::anyhow!("the cell stopped listening: {e}"))?;
                trace!(sid = %open.sid, "nurse.cell.fed");
            }
            Way::Waits => {
                trace!(sid = %open.sid, "nurse.bloom.waits");
                if !waited {
                    self.takes_up_the_waiting();
                }
            }
            Way::Raise => self.raise(open, shape).await,
        }
        Ok(())
    }

    fn place(&self, held: &mut Held, open: &Open, shape: &Shape) -> Way {
        if let Some((id, cell)) = held.cell_of(&open.sid) {
            if cell.open {
                return Way::Waits;
            }
            let stale = cell.ephemeral || cell.silence.is_cancelled() || !shape.worded || cell.grows != shape.grows
                || (shape.grafted > 0 && cell.grown != shape.grafted);
            if stale {
                trace!(sid = %open.sid, grafted = shape.grafted, "nurse.cell.raised-anew");
                held.lets_go(id);
            } else if let Some(cell) = held.cells.get_mut(&id) {
                cell.wilted = false;
                cell.last_touched = now_ms();
                return Way::Fed(cell.feed.clone());
            }
        }
        if let Some(id) = held.empty_for(&open.model)
            && let Some(feed) = held.takes_in(id, open, shape)
        {
            self.pulse(held, TOOK_UP_A_BLOOM);
            return Way::Fed(feed);
        }
        if !self.0.nurse.raises() {
            return Way::Waits;
        }
        if held.not_open() + held.raising >= self.0.limits.max_cells() {
            let Some(wilted) = held.longest_wilted() else {
                return Way::Waits;
            };
            held.lets_go(wilted);
            warn!(cell = wilted, "nurse.cell.evict.lru");
            metrics::counter!("hum_cell_evictions_total", "reason" => "lru").increment(1);
            self.pulse(held, "cell-evicted");
        }
        held.raising += 1;
        Way::Raise
    }

    fn has_a_cell_for(&self, held: &Held, open: &Open) -> bool {
        if let Some((_, cell)) = held.cell_of(&open.sid) {
            return !cell.open;
        }
        held.empty_for(&open.model).is_some()
            || (self.0.nurse.raises()
                && (held.not_open() + held.raising < self.0.limits.max_cells() || held.longest_wilted().is_some()))
    }

    fn takes_up_the_waiting(&self) {
        let nest = self.clone();
        tokio::spawn(async move {
            loop {
                let next = {
                    let mut held = nest.0.held.lock();
                    let mut seen = HashSet::new();
                    let at = held.waiting.iter().position(|open| seen.insert(open.sid.as_str()) && nest.has_a_cell_for(&held, open));
                    at.and_then(|at| held.waiting.remove(at))
                };
                let Some(open) = next else { return };
                if let Err(e) = nest.grow(open, true).await {
                    warn!(err = %e, "nurse.bloom.waited.failed");
                }
            }
        });
    }

    async fn raise(&self, open: Open, shape: Shape) {
        let hum_sid = hum_identity::HumId::parse(&open.sid).unwrap_or_else(|_| hum_identity::HumId::from_foreign(&open.sid));
        let mut egg = Egg::new(hum_sid, open.model.clone(), self.0.ground.home.clone());
        egg.prompt = shape.body.clone();
        egg.bounds = self.0.limits.bounds.clone();

        let cell = match self.0.nurse.raise(egg).await {
            Ok(cell) => cell,
            Err(e) => {
                self.0.held.lock().raising -= 1;
                self.sound(json!({ "chi": "error", "sid": open.sid, "code": "cell-not-raised", "message": format!("the cell could not be raised: {e}") }));
                self.takes_up_the_waiting();
                return;
            }
        };
        let feed = cell.feed.clone();
        self.settles(cell, Some((&open, &shape)));
        if feed.send(open.tone).await.is_err() {
            warn!(sid = %open.sid, "nurse.cell.feed.closed");
        }
        trace!(sid = %open.sid, "nurse.cell.spawned");
    }

    pub fn be(&self, cell: Cell) {
        self.settles(cell, None);
        self.takes_up_the_waiting();
    }

    fn settles(&self, cell: Cell, raised_for: Option<(&Open, &Shape)>) {
        let id = CELLS.fetch_add(1, Ordering::SeqCst);
        let bounded = !cell.open;
        {
            let mut held = self.0.held.lock();
            held.emptied += 1;
            let emptied = held.emptied;
            held.cells.insert(id, Kept {
                model: cell.model.clone(),
                open: cell.open,
                ephemeral: cell.ephemeral,
                feed: cell.feed.clone(),
                silence: cell.silence.clone(),
                sid: None,
                bloom: None,
                unfurled: false,
                wilted: true,
                last_touched: now_ms(),
                reaching: HashSet::new(),
                emptied,
                grown: 0,
                grows: String::new(),
            });
            match raised_for {
                Some((open, shape)) => {
                    held.raising -= 1;
                    held.takes_in(id, open, shape);
                    self.pulse(&held, "cell-spawned");
                }
                None => {
                    metrics::gauge!("hum_cell_count").set((held.cells.len() + held.raising) as f64);
                    self.sound(json!({ "chi": "pulse", "kind": "cell-ready", "cell": id.to_string(), "model": cell.model, "headroom": self.room(&held) }));
                }
            }
        }
        trace!(cell = id, model = %cell.model, open = cell.open, "nurse.cell.settled");

        let dispatch = {
            let nest = self.clone();
            let says = cell.mmm.clone();
            tokio::spawn(async move {
                let mut says = says.lock().await;
                while let Some(mut grew) = says.recv().await {
                    let chi = grew.get("chi").and_then(Value::as_str).unwrap_or("").to_string();
                    if chi.is_empty() {
                        continue;
                    }
                    let closes = chi == "wilt" || chi == "error";
                    let sid = {
                        let mut held = nest.0.held.lock();
                        match held.said(id, &chi, grew.get("callId").and_then(Value::as_str)) {
                            Said::Gone => break,
                            Said::Unheard => None,
                            Said::For { sid, emptied } => {
                                if emptied {
                                    nest.pulse(&held, "cell-idle");
                                }
                                Some(sid)
                            }
                        }
                    };
                    let Some(sid) = sid else {
                        trace!(cell = id, %chi, "nurse.cell.empty.said");
                        continue;
                    };
                    if let Some(obj) = grew.as_object_mut() {
                        obj.insert("sid".into(), Value::String(sid));
                    }
                    nest.sound(grew);
                    if closes {
                        nest.takes_up_the_waiting();
                    }
                }
                trace!(cell = id, "nurse.dispatch.exit");
            })
        };

        let idle_task = bounded.then(|| self.holds_to_its_bounds(id, cell.silence.clone()));

        let nest = self.clone();
        tokio::spawn(async move {
            let exit_code = cell.emerged.await.unwrap_or(1);
            let _ = dispatch.await;
            if let Some(idle_task) = idle_task {
                idle_task.abort();
            }
            {
                let mut held = nest.0.held.lock();
                let (mut left, kept) = match held.removes(id) {
                    Some(left) => (left, true),
                    None => match held.leaving.remove(&id) {
                        Some(left) => (left, false),
                        None => return,
                    },
                };
                if !left.wilted
                    && let Some(sid) = left.sid.take()
                    && !held.of_sid.contains_key(&sid)
                {
                    match left.bloom.take().filter(|_| !left.unfurled) {
                        Some(bloom) => held.waiting.push_front(bloom),
                        None => nest.sound(json!({
                            "chi": "wilt",
                            "sid": sid,
                            "reason": if exit_code == 0 { "stop" } else { "error" },
                            "exitCode": exit_code,
                        })),
                    }
                }
                if kept {
                    nest.pulse(&held, "cell-died");
                }
            }
            nest.takes_up_the_waiting();
            trace!(cell = id, exit_code, "nurse.cell.exit");
        });
    }

    pub(super) fn leaves(&self, id: u64, kind: &str) -> bool {
        {
            let mut held = self.0.held.lock();
            if !held.lets_go(id) {
                return false;
            }
            self.pulse(&held, kind);
        }
        self.takes_up_the_waiting();
        true
    }

    pub async fn cancel(&self, tone: Value) {
        let sid = tone.get("sid").and_then(Value::as_str).unwrap_or("").to_string();
        let gate = self.0.gates.of(&sid);
        let _turn = gate.lock().await;
        let feed = {
            let mut held = self.0.held.lock();
            let waited = held.waiting.len();
            held.waiting.retain(|open| open.sid != sid);
            let mut closed = held.waiting.len() != waited;
            let feed = match held.cell_of(&sid).map(|(id, cell)| (id, cell.open, cell.feed.clone())) {
                Some((id, true, feed)) => {
                    held.empties(id);
                    closed = true;
                    self.pulse(&held, "cell-idle");
                    Some(feed)
                }
                Some((id, false, feed)) => {
                    if let Some(cell) = held.cells.get_mut(&id) {
                        cell.reaching.clear();
                    }
                    Some(feed)
                }
                None => None,
            };
            if closed {
                self.sound(json!({ "chi": "wilt", "sid": sid, "reason": "cancel" }));
            }
            feed
        };
        if let Some(feed) = feed {
            let _ = feed.send(tone).await;
        }
        self.takes_up_the_waiting();
    }

    pub async fn feeds(&self, sid: &str, tone: Value) {
        let feed = {
            let mut held = self.0.held.lock();
            let id = held.of_sid.get(sid).copied();
            id.and_then(|id| held.cells.get_mut(&id)).map(|cell| {
                if tone.get("chi").and_then(Value::as_str) == Some("tendril-result")
                    && let Some(call_id) = tone.get("callId").and_then(Value::as_str)
                {
                    cell.reaching.remove(call_id);
                }
                cell.last_touched = now_ms();
                cell.feed.clone()
            })
        };
        if let Some(feed) = feed {
            let _ = feed.send(tone).await;
        }
    }

    pub fn humd_went_away(&self) {
        let mut held = self.0.held.lock();
        held.cells.clear();
        held.leaving.clear();
        held.of_sid.clear();
        held.waiting.clear();
        self.pulse(&held, "cell-died");
    }
}

fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64).unwrap_or(0)
}

