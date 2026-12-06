use std::num::NonZeroUsize;
use std::sync::Arc;

use anyhow::{Context, Result};
use serde_json::{json, Value};
use tracing::{info, trace, warn};

use crate::mcp::{self, Bridge, ToolDef};
use crate::{Ground, Nest, NestConfig, Nurse};
use thrum_core::Role;

use hum_thrum::{Bee, Event, Options, Refused};

#[derive(Debug, Clone)]
pub struct NurseAdvert {
    pub hive: String,
    pub label: String,
    pub version: String,
    pub models: Vec<String>,
    pub source: Option<String>,
}

pub async fn serve_nurse<N: Nurse + 'static>(nurse: Arc<N>, advert: NurseAdvert) -> Result<()> {
    let limits = NestConfig::for_hive(&advert.hive);
    let home = hum_paths::hive_state_dir(&advert.hive).join("nest");
    std::fs::create_dir_all(&home).with_context(|| format!("make the nest at {}", home.display()))?;
    let home = home.to_string_lossy().to_string();
    let propensity_str = match nurse.propensity() {
        crate::Propensity::StatefulSession => "stateful_session",
        crate::Propensity::StatelessPerCall => "stateless_per_call",
        crate::Propensity::EphemeralPerCall => "ephemeral_per_call",
    };
    let hello = json!({
        "version": &advert.version,
        "models": &advert.models,
        "propensity": { "statefulness": propensity_str, "wire": &advert.hive },
        "chis": ["hello", "prompt", "cancel", "cleanup", "curate", "tendril-result", "unfurl", "wilt", "error", "tendril-reach", "tendril-info", "pulse"],
        "headroom": limits.headroom(nurse.raises().then_some(0), 0, 0),
        "source": advert.source.clone().unwrap_or_default(),
    });
    info!(hive = %advert.hive, models = ?advert.models, "nurse.linking");
    let mut bee = Bee::link(Options::new(&advert.hive, &advert.label, Role::Nurse).hello(hello))
        .await
        .with_context(|| format!("link the {} bee of {}", advert.label, advert.hive))?;
    info!(hive = %advert.hive, bee = %bee.id(), models = ?advert.models, "nurse.nestled");
    let write_half = bee.sender();
    let first_model = advert.models.first().cloned().unwrap_or_default();

    let pool = NonZeroUsize::new(limits.max_cells()).unwrap_or(NonZeroUsize::MIN);
    let sigils = pool.saturating_mul(NonZeroUsize::new(4).unwrap_or(NonZeroUsize::MIN));
    let write_for_bridge = write_half.clone();
    let namer = nurse.clone();
    let bridge = Bridge::new(
        sigils,
        Arc::new(move |tone: Value| {
            write_for_bridge.send(tone);
        }),
        Arc::new(move |call: &Value| namer.call_id(call)),
    );
    let mcp_addr = mcp::serve(bridge.clone()).await.context("serve the nest's mcp")?;
    let mcp_url = format!("http://{}", mcp_addr);
    info!(%mcp_url, "nurse.mcp.up");

    let nest = {
        let sounds = write_half.clone();
        let ground = Ground { home: home.clone(), first_model, mcp_url: Some(mcp_url) };
        Nest::new(nurse.clone(), limits, ground, move |tone: Value| sounds.send(tone))
    };

    while let Some(event) = bee.next().await {
        let tone = match event {
            Event::Tone(tone) => tone,
            Event::Astray => {
                nest.humd_went_away();
                continue;
            }
            Event::Nestled | Event::Advisory(_) => continue,
            Event::Refused(why) => return Err(Refused(why).into()),
        };
        if nurse.hears(&tone, &nest) {
            continue;
        }
        let chi = tone.get("chi").and_then(Value::as_str).unwrap_or("");
        let sid = tone.get("sid").and_then(Value::as_str).map(str::to_string).unwrap_or_default();

        match chi {
            "prompt" => {
                if !sid.is_empty() {
                    bridge.offer(&sid, ToolDef::all_in(tone.get("tools")));
                }
                let nest = nest.clone();
                tokio::spawn(async move {
                    if let Err(e) = nest.opens(tone).await {
                        warn!(err = %e, "nurse.prompt.handle.failed");
                    }
                });
            }
            "cleanup" => {
                if !sid.is_empty() {
                    bridge.forget(&sid);
                }
            }
            "cancel" => {
                if !sid.is_empty() {
                    let nest = nest.clone();
                    tokio::spawn(async move { nest.cancel(tone).await });
                }
            }
            "curate" => {
                if !sid.is_empty() {
                    let nurse = nurse.clone();
                    let home = home.clone();
                    let sid = sid.clone();
                    tokio::spawn(async move {
                        let hum_sid = hum_identity::HumId::parse(&sid)
                            .unwrap_or_else(|_| hum_identity::HumId::from_foreign(&sid));
                        match nurse.curate(&hum_sid, &home).await {
                            Ok(report) => trace!(sid = %sid, trimmed = report.trimmed(), "nurse.curate.done"),
                            Err(e) => warn!(sid = %sid, err = %e, "nurse.curate.failed"),
                        }
                    });
                }
            }
            "tendril-result" => {
                let resolved_by_bridge = tone.get("callId").and_then(Value::as_str)
                    .is_some_and(|cid| bridge.resolve(cid, tone.clone()));
                if !resolved_by_bridge && !sid.is_empty() {
                    let nest = nest.clone();
                    tokio::spawn(async move { nest.feeds(&sid, tone).await });
                }
            }
            "breath" | "echo" | "" => {}
            other => {
                trace!(chi = other, "nurse.unknown.chi");
            }
        }
    }
    Ok(())
}
