//! The keeper as a nurse on the thrum: what humd sounds goes to the
//! [`Keeper`], what the keeper gives back is sounded, and the room its
//! flowers have is claimed each time it changes.

use anyhow::Result;
use hum_thrum::{Bee, Event, Options};
use serde_json::{json, Value};
use thrum_core::Role;
use tracing::{error, info, warn};

use crate::keeper::Keeper;
use crate::{HIVE, SOURCE, VERSION};

fn hello(keeper: &Keeper) -> Value {
    json!({
        "version": VERSION,
        "models": keeper.flowers(),
        "headroom": keeper.headroom(),
        "propensity": { "statefulness": "stateless", "richness": "lean", "wire": HIVE },
        "chis": ["hello", "prompt", "cancel", "unfurl", "wilt", "error", "pulse"],
        "source": SOURCE,
    })
}

/// A visit waiting is a cell ready to grow; one that left, or a bloom
/// that came to wait, is room gone.
fn claim(bee: &Bee, keeper: &Keeper, claimed: &mut Value) {
    let now = keeper.headroom();
    if now == *claimed {
        return;
    }
    let grew = now["freeSlots"].as_u64() > claimed["freeSlots"].as_u64();
    bee.send(json!({ "chi": "pulse", "kind": if grew { "cell-ready" } else { "cell-idle" }, "headroom": now }));
    *claimed = now;
}

pub async fn keep(label: &str, flowers: Vec<String>) -> Result<()> {
    let hive_of = |bid: &str| hum_identity::entry(bid).filter(|e| !e.exited).map(|e| e.hive);
    let mut keeper = Keeper::new(HIVE, flowers, Box::new(hive_of));
    let key = hum_identity::enter_as(HIVE, label, Role::Nurse.as_str())?;
    let mut bee = Bee::spawn(Options::new(HIVE, label, Role::Nurse).hello(hello(&keeper)), key);
    let mut claimed = keeper.headroom();
    loop {
        match bee.next().await {
            Some(Event::Nestled) => info!(flowers = ?keeper.flowers(), "beekeeper.nestled"),
            Some(Event::Tone(tone)) => {
                for out in keeper.hear(&tone) {
                    bee.send(out);
                }
                claim(&bee, &keeper, &mut claimed);
            }
            Some(Event::Astray) => {
                warn!("beekeeper.astray: humd went away, and every open bloom with it");
                keeper.astray();
                claim(&bee, &keeper, &mut claimed);
            }
            Some(Event::Advisory(a)) => info!(code = %a.code, "beekeeper.advisory"),
            Some(Event::Refused(why)) => {
                error!(%why, "beekeeper.refused");
                std::process::exit(3);
            }
            None => {
                error!("beekeeper.client.stopped");
                std::process::exit(1);
            }
        }
    }
}
