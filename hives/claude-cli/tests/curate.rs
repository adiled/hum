use std::time::{Duration, Instant};

use claude_cli::ClaudeCliNurse;
use hum_nest::Nurse;

#[tokio::test]
async fn curating_a_sid_with_no_transcript_runs_no_claude() {
    let home = tempfile::tempdir().expect("tempdir");
    unsafe {
        std::env::set_var("HOME", home.path());
        std::env::set_var("CLAUDE_CLI_PATH", "/no/claude/here");
    }
    let sid = hum_identity::HumId::from_foreign("ses_never_prompted");
    let report = ClaudeCliNurse.curate(&sid, "/tmp").await.expect("a sid with nothing to compact is not a failure");
    assert_eq!((report.bytes_before, report.bytes_after), (0, 0));
}

#[tokio::test]
async fn no_cell_holding_a_session_lets_it_go_at_once() {
    let started = Instant::now();
    assert!(claude_cli::cell::let_go("ses_held_by_none", Duration::from_secs(5)).await);
    assert!(started.elapsed() < Duration::from_secs(1));
}
