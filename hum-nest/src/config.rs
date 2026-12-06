use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracing::warn;

use crate::process::Bounds;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NestConfig {
    pub max_cells: usize,
    pub idle_ms: u64,
    pub bounds: Bounds,
}

impl Default for NestConfig {
    fn default() -> Self {
        Self {
            max_cells: 8,
            idle_ms: 300_000,
            bounds: Bounds::default(),
        }
    }
}

impl NestConfig {
    pub fn for_hive(hive: &str) -> Self {
        let path = hum_paths::hive_config(hive);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::from_hive_config(&raw).unwrap_or_else(|e| {
            warn!(path = %path.display(), err = %e, "nest.config.invalid — using the default limits");
            Self::default()
        })
    }

    pub fn from_hive_config(raw: &str) -> serde_json::Result<Self> {
        let config: Value = serde_json::from_str(raw)?;
        match config.get("nest") {
            Some(nest) => serde_json::from_value(nest.clone()),
            None => Ok(Self::default()),
        }
    }

    pub fn max_cells(&self) -> usize {
        self.max_cells.max(1)
    }

    pub fn headroom(&self, raises: bool, not_open: usize, open: usize, empty: usize) -> Value {
        let (to_raise, held) = if raises {
            (self.max_cells().saturating_sub(not_open), self.max_cells())
        } else {
            (0, not_open)
        };
        json!({"freeSlots": to_raise + empty, "totalSlots": (held + open).max(1)})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hive_without_a_nest_section_gets_the_defaults() {
        assert_eq!(NestConfig::from_hive_config("{}").unwrap(), NestConfig::default());
        assert_eq!(NestConfig::from_hive_config(r#"{"defaultModel": "x"}"#).unwrap(), NestConfig::default());
    }

    #[test]
    fn a_hive_says_its_own_limits_and_the_rest_default() {
        let cfg = NestConfig::from_hive_config(r#"{"nest": {"maxCells": 2, "bounds": {"rssBytes": 1048576}}}"#).unwrap();
        assert_eq!(cfg.max_cells, 2);
        assert_eq!(cfg.idle_ms, NestConfig::default().idle_ms);
        assert_eq!(cfg.bounds.rss_bytes, Some(1_048_576));
    }

    #[test]
    fn headroom_is_what_is_left_under_the_limit() {
        let cfg = NestConfig { max_cells: 2, ..NestConfig::default() };
        assert_eq!(cfg.headroom(true, 0, 0, 0), json!({"freeSlots": 2, "totalSlots": 2}));
        assert_eq!(cfg.headroom(true, 2, 0, 0), json!({"freeSlots": 0, "totalSlots": 2}));
        assert_eq!(cfg.headroom(true, 5, 0, 0), json!({"freeSlots": 0, "totalSlots": 2}));
        let none = NestConfig { max_cells: 0, ..NestConfig::default() };
        assert_eq!(none.headroom(true, 0, 0, 0), json!({"freeSlots": 1, "totalSlots": 1}));
    }

    #[test]
    fn a_nest_that_raises_no_cell_has_the_room_of_its_empty_cells() {
        let cfg = NestConfig::default();
        assert_eq!(cfg.headroom(false, 0, 0, 0), json!({"freeSlots": 0, "totalSlots": 1}), "with no cell it is full");
        assert_eq!(cfg.headroom(false, 0, 3, 2), json!({"freeSlots": 2, "totalSlots": 3}));
        assert_eq!(cfg.headroom(false, 2, 1, 2), json!({"freeSlots": 2, "totalSlots": 3}), "every cell it holds is counted");
    }

    #[test]
    fn empty_cells_add_to_the_room_of_a_nest_that_raises() {
        let cfg = NestConfig { max_cells: 2, ..NestConfig::default() };
        assert_eq!(cfg.headroom(true, 1, 3, 1), json!({"freeSlots": 2, "totalSlots": 5}));
    }
}
