use std::time::Duration;

use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::warn;

use super::{now_ms, Nest};

const IDLE_CHECK: Duration = Duration::from_secs(30);

impl Nest {
    pub(super) fn holds_to_its_bounds(&self, id: u64, silence: CancellationToken) -> JoinHandle<()> {
        if let Some(ms) = self.0.limits.bounds.wall_clock_ms {
            let nest = self.clone();
            tokio::spawn(async move {
                if nest.outlived(id, silence, Duration::from_millis(ms)).await {
                    warn!(cell = id, wall_clock_ms = ms, "nurse.cell.wall-clock.kill");
                }
            });
        }
        let nest = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(IDLE_CHECK).await;
                let now = now_ms();
                let Some((idle, age)) = nest.0.held.lock().cells.get(&id)
                    .map(|cell| (cell.idle(now, nest.0.limits.idle_ms), now.saturating_sub(cell.last_touched))) else { return };
                if idle {
                    if nest.leaves(id, "cell-evicted") {
                        warn!(cell = id, age_ms = age, "nurse.cell.idle.kill");
                    }
                    return;
                }
            }
        })
    }

    pub(super) async fn outlived(&self, id: u64, silence: CancellationToken, wall_clock: Duration) -> bool {
        tokio::select! {
            _ = silence.cancelled() => return false,
            _ = tokio::time::sleep(wall_clock) => {}
        }
        self.leaves(id, "cell-evicted")
    }
}
