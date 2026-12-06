//! `beekeeper` keeps the flowers; `beekeeper cell [flower]` makes this
//! terminal a cell for one. `--as <label>` names the bee, so two cells
//! can be two bees.

use anyhow::{bail, Result};

#[tokio::main]
async fn main() -> Result<()> {
    hum_paths::init();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut label = None;
    if let Some(at) = args.iter().position(|a| a == "--as") {
        if at + 1 >= args.len() {
            bail!("--as takes the bee's label");
        }
        label = Some(args.remove(at + 1));
        args.remove(at);
    }
    let flowers = beekeeper::flowers();
    match args.first().map(String::as_str) {
        None => {
            tracing_subscriber::fmt()
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_from_default_env()
                        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
                )
                .init();
            beekeeper::nurse::keep(label.as_deref().unwrap_or("main"), flowers).await
        }
        Some("cell") => {
            let flower = args.get(1).cloned().unwrap_or_else(|| flowers[0].clone());
            beekeeper::cell::cell(label.as_deref().unwrap_or("cell"), &flower).await
        }
        Some(other) => bail!("beekeeper: no such thing as {other:?}; it keeps flowers with no argument, and `cell [flower]` makes this terminal a cell for one"),
    }
}
