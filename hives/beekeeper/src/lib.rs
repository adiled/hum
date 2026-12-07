pub mod keeper;
pub mod nurse;
pub mod cell;

use serde_json::Value;

pub const HIVE: &str = "beekeeper";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SOURCE: &str = "https://github.com/adiled/hum/tree/main/hives/beekeeper";

pub fn flowers() -> Vec<String> {
    let named = |names: Vec<String>| -> Option<Vec<String>> {
        let names: Vec<String> = names.into_iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
        (!names.is_empty()).then_some(names)
    };
    let from_env = std::env::var("HUM_BEEKEEPER_FLOWERS").ok().and_then(|v| named(v.split(',').map(str::to_string).collect()));
    let from_config = || {
        let config: Value = serde_json::from_str(&std::fs::read_to_string(hum_paths::hive_config(HIVE)).ok()?).ok()?;
        named(config.get("flowers")?.as_array()?.iter().filter_map(|f| f.as_str().map(str::to_string)).collect())
    };
    let from_user = || named(vec![std::env::var("USER").unwrap_or_default()]);
    from_env.or_else(from_config).or_else(from_user).unwrap_or_else(|| vec!["flower".into()])
}
