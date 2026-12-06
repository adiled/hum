use serde::Deserialize;
use tracing::warn;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Thinking {
    pub interleaved: bool,
    pub adaptive: bool,
    pub shown: bool,
}

impl Default for Thinking {
    fn default() -> Self {
        Self { interleaved: false, adaptive: false, shown: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub thinking: Thinking,
    pub built_ins: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            thinking: Thinking::default(),
            built_ins: crate::BUILT_INS.iter().map(|tool| tool.to_string()).collect(),
        }
    }
}

impl Settings {
    pub fn read() -> Self {
        let path = hum_paths::hive_config(crate::HIVE);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::from_hive_config(&raw).unwrap_or_else(|e| {
            warn!(path = %path.display(), err = %e, "claude-cli.config.invalid — using the defaults");
            Self::default()
        })
    }

    pub fn from_hive_config(raw: &str) -> serde_json::Result<Self> {
        serde_json::from_str(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hive_config_without_these_sections_gets_the_defaults() {
        assert_eq!(Settings::from_hive_config("{}").unwrap(), Settings::default());
        assert_eq!(Settings::from_hive_config(r#"{"nest": {"maxCells": 2}}"#).unwrap(), Settings::default());
        let defaults = Settings::default();
        assert!(!defaults.thinking.interleaved && !defaults.thinking.adaptive && defaults.thinking.shown);
        assert_eq!(defaults.built_ins, crate::BUILT_INS);
    }

    #[test]
    fn a_hive_config_says_its_own_thinking_and_built_ins_and_the_rest_default() {
        let settings = Settings::from_hive_config(r#"{"thinking": {"interleaved": true}, "builtIns": []}"#).unwrap();
        assert_eq!(settings.thinking, Thinking { interleaved: true, ..Thinking::default() });
        assert!(settings.built_ins.is_empty());
    }
}
