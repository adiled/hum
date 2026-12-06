use serde_json::Value;

use hum_nest::Egg;

use crate::Settings;

pub const BUILT_INS: &[&str] = &["Agent", "TaskCreate", "TaskGet", "TaskList", "TaskUpdate", "WebFetch", "WebSearch"];

pub enum Session<'a> {
    Resume(&'a str),
    Begin(&'a str),
}

pub fn effort_for_claude(effort: &str) -> &str {
    match effort {
        "medium" | "high" | "xhigh" | "max" => effort,
        _ => "low",
    }
}

pub fn build_argv(spec: &Egg, session: Session<'_>, settings: &Settings) -> Vec<String> {
    let mut argv: Vec<String> = [
        "-p",
        "--verbose",
        "--dangerously-skip-permissions",
        "--disable-slash-commands",
        "--input-format", "stream-json",
        "--output-format", "stream-json",
        "--include-partial-messages",
        "--replay-user-messages",
        "--strict-mcp-config",
        "--setting-sources", "user",
    ]
    .map(str::to_owned)
    .to_vec();
    argv.extend(["--model".into(), spec.model_id.clone()]);
    let asks = spec.prompt.tools.iter().flatten().any(|tool| tool.get("name").and_then(Value::as_str) == Some(crate::reach::ASK));
    let built_ins: Vec<&str> = settings.built_ins.iter().map(String::as_str).chain(asks.then_some(crate::reach::ASK)).collect();
    argv.extend(["--tools".into(), built_ins.join(",")]);
    if asks {
        argv.extend(["--permission-prompt-tool".into(), "stdio".into()]);
    }
    if let Some(allowed) = spec.prompt.allowed_tools.as_ref().filter(|a| !a.is_empty()) {
        argv.extend(["--allowed-tools".into(), allowed.join(" ")]);
    }
    if let Some(system) = spec.prompt.system_prompt.as_deref().filter(|s| !s.is_empty()) {
        argv.extend(["--system-prompt".into(), system.to_owned()]);
    }
    match &spec.prompt.trellis {
        Some(schema @ Value::Object(_)) => argv.extend(["--json-schema".into(), schema.to_string()]),
        Some(Value::String(shape)) if shape == "json" => argv.extend(["--json-schema".into(), r#"{"type":"object"}"#.into()]),
        _ => {}
    }
    if let Some(effort) = spec.prompt.sepal.as_ref().and_then(|s| s.effort.as_deref()) {
        argv.extend(["--effort".into(), effort_for_claude(effort).to_owned()]);
    }
    match session {
        Session::Resume(id) => argv.extend(["--resume".into(), id.to_owned()]),
        Session::Begin(id) => argv.extend(["--session-id".into(), id.to_owned()]),
    }
    argv
}

pub fn build_env(settings: &Settings) -> Vec<(String, String)> {
    let mut env: Vec<(&str, String)> = vec![
        ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1".into()),
        ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1".into()),
        ("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1".into()),
        ("CLAUDE_CODE_DISABLE_FAST_MODE", "1".into()),
        ("ENABLE_TOOL_SEARCH", "false".into()),
        ("MAX_MCP_OUTPUT_TOKENS", crate::reach::TOKENS_MOST.to_string()),
        ("HOME", hum_paths::home().to_string_lossy().into_owned()),
    ];
    if let Ok(path) = std::env::var("PATH") {
        env.push(("PATH", path));
    }
    if !settings.thinking.interleaved {
        env.push(("DISABLE_INTERLEAVED_THINKING", "1".into()));
    }
    if !settings.thinking.adaptive {
        env.push(("CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING", "1".into()));
    }
    if settings.thinking.shown {
        env.push(("CLAUDE_CODE_THINKING_DISPLAY_UPDATES", "0".into()));
    }
    env.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Thinking;

    fn egg() -> Egg {
        Egg::new(hum_identity::HumId::mint(), "claude-haiku-4-5", "/tmp")
    }

    fn argv_of(spec: &Egg, session: Session<'_>) -> Vec<String> {
        build_argv(spec, session, &Settings::default())
    }

    fn after<'a>(argv: &'a [String], flag: &str) -> &'a str {
        let i = argv.iter().position(|a| a == flag).unwrap_or_else(|| panic!("{flag} in {argv:?}"));
        &argv[i + 1]
    }

    fn set(env: &[(String, String)], key: &str) -> Option<String> {
        env.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    #[test]
    fn argv_includes_basics() {
        let argv = argv_of(&egg(), Session::Begin("s"));
        for flag in ["-p", "--verbose", "--dangerously-skip-permissions", "--strict-mcp-config", "--replay-user-messages"] {
            assert!(argv.iter().any(|a| a == flag), "{flag}");
        }
        assert_eq!(after(&argv, "--model"), "claude-haiku-4-5");
        assert_eq!(after(&argv, "--input-format"), "stream-json");
        assert!(!argv.iter().any(|a| a == "--mcp-config"), "its tools come from its cell alone");
    }

    #[test]
    fn a_project_s_own_settings_stay_out() {
        assert_eq!(after(&argv_of(&egg(), Session::Begin("s")), "--setting-sources"), "user");
    }

    #[test]
    fn argv_names_the_built_ins_a_cell_keeps_and_no_others() {
        let argv = argv_of(&egg(), Session::Begin("s"));
        assert_eq!(after(&argv, "--tools"), BUILT_INS.join(","));
        assert!(!argv.iter().any(|a| a == "--disallowed-tools"));
        let none = build_argv(&egg(), Session::Begin("s"), &Settings { built_ins: vec![], ..Settings::default() });
        assert_eq!(after(&none, "--tools"), "", "an empty list keeps none");
    }

    #[test]
    fn argv_takes_the_prompts_system_prompt_and_allowed_tools() {
        let mut spec = egg();
        spec.prompt.system_prompt = Some("Be terse.".into());
        spec.prompt.allowed_tools = Some(vec!["mcp__hum__bash".into()]);
        let argv = argv_of(&spec, Session::Begin("s"));
        assert_eq!(after(&argv, "--system-prompt"), "Be terse.");
        assert_eq!(after(&argv, "--allowed-tools"), "mcp__hum__bash");
    }

    #[test]
    fn a_trellis_and_an_effort_reach_the_cli() {
        let mut spec = egg();
        spec.prompt.trellis = Some(serde_json::json!("json"));
        spec.prompt.sepal = Some(thrum_core::Sepal { effort: Some("minimal".into()), budget: None });
        let argv = argv_of(&spec, Session::Begin("s"));
        assert_eq!(after(&argv, "--json-schema"), r#"{"type":"object"}"#);
        assert_eq!(after(&argv, "--effort"), "low");
    }

    #[test]
    fn a_session_is_resumed_or_begun() {
        assert_eq!(after(&argv_of(&egg(), Session::Resume("abc-123")), "--resume"), "abc-123");
        assert_eq!(after(&argv_of(&egg(), Session::Begin("def-456")), "--session-id"), "def-456");
    }

    #[test]
    fn env_turns_off_what_a_cell_must_not_do() {
        let env = build_env(&Settings::default());
        assert_eq!(set(&env, "ENABLE_TOOL_SEARCH").as_deref(), Some("false"));
        assert_eq!(set(&env, "MAX_MCP_OUTPUT_TOKENS"), Some(crate::reach::TOKENS_MOST.to_string()));
    }

    #[test]
    fn thinking_is_as_the_hive_config_says() {
        let env = build_env(&Settings::default());
        assert_eq!(set(&env, "DISABLE_INTERLEAVED_THINKING"), None, "claude thinks as it would anywhere");
        assert_eq!(set(&env, "CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING"), None);
        assert_eq!(set(&env, "CLAUDE_CODE_THINKING_DISPLAY_UPDATES").as_deref(), Some("0"), "its words are shown");
        let thinking = Thinking { interleaved: false, adaptive: false, shown: false };
        let env = build_env(&Settings { thinking, ..Settings::default() });
        assert_eq!(set(&env, "DISABLE_INTERLEAVED_THINKING").as_deref(), Some("1"));
        assert_eq!(set(&env, "CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING").as_deref(), Some("1"));
        assert_eq!(set(&env, "CLAUDE_CODE_THINKING_DISPLAY_UPDATES"), None, "the display is left to claude");
    }

    #[test]
    fn claude_may_ask_its_questions_only_when_the_bloom_offers_an_asker() {
        let plain = argv_of(&egg(), Session::Begin("s"));
        assert!(!after(&plain, "--tools").contains(crate::reach::ASK));
        assert!(!plain.iter().any(|a| a == "--permission-prompt-tool"));
        let mut spec = egg();
        spec.prompt.tools = Some(vec![serde_json::json!({ "name": crate::reach::ASK })]);
        let asking = argv_of(&spec, Session::Begin("s"));
        assert!(after(&asking, "--tools").ends_with(&format!(",{}", crate::reach::ASK)));
        assert_eq!(after(&asking, "--permission-prompt-tool"), "stdio");
    }
}
