use std::sync::Arc;

use anyhow::Result;
use hum_nest::{serve_nurse, NurseAdvert};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    hum_paths::init();
    let filter = EnvFilter::try_from_env("HUM_LOG_LEVEL")
        .unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .compact()
        .init();

    match claude_cli::claude_program() {
        Ok(cli) => info!(claude = %cli.display(), "claude-cli.program"),
        Err(e) => warn!("claude-cli.program-missing — {e}"),
    }

    let nurse = Arc::new(claude_cli::ClaudeCliNurse);

    let models = claude_cli::advertised_models();
    info!(?models, "claude-cli.models");

    let advert = NurseAdvert {
        hive: claude_cli::HIVE.to_string(),
        label: "main".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        models,
        source: Some("https://github.com/adiled/hum/tree/main/hives/claude-cli".to_string()),
    };

    serve_nurse(nurse, advert).await
}
