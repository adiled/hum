//! The hive whole: a humd, the keeper as its own process, a bee of
//! another hive opening blooms on the flower, and a bee of this hive
//! visiting it.

mod common;

use common::*;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn a_bloom_opened_by_one_bee_is_grown_by_another_s_visit() {
    let k = Keeper::keeping("clover").await;
    let mut asks = Forager::link(OTHER, "asks-clover").await;
    asks.breathed(&k.flower).await;
    let mut visits = Forager::link(beekeeper::HIVE, "visits-clover").await;

    asks.send(json!({"chi": "prompt", "sid": "ask-clover", "modelId": k.flower, "systemPrompt": "be brief",
                     "content": [{"kind": "text", "text": "what is in flower?"}]}));
    assert!(asks.still_open("ask-clover").await, "a bloom with no visit stays open and waits");

    visits.open("visit-clover", &k.flower, "");
    let carried = visits.bloom("visit-clover").await;
    assert_eq!(carried.ended(), "wilt stop", "{carried:?}");
    assert_eq!(carried.said, "what is in flower?", "the keeper adds no words");
    let beside = &carried.ext[beekeeper::HIVE];
    assert_eq!(beside["sid"], "ask-clover", "{carried:?}");
    assert_eq!(beside["systemPrompt"], "be brief", "{carried:?}");
    assert_eq!(beside["bid"], asks.id(), "humd says who opened it: {carried:?}");
    assert_eq!(beside["hive"], OTHER, "{carried:?}");

    visits.open("visit-clover", &k.flower, "the clover is");
    let grown = asks.bloom("ask-clover").await;
    assert_eq!(grown.ended(), "wilt stop", "{grown:?}");
    assert_eq!(grown.said, "the clover is");

    asks.open("ask-clover", &k.flower, "and after it?");
    let next = visits.bloom("visit-clover").await;
    assert_eq!(next.said, "and after it?", "the visit that brought an answer was waiting for the next bloom");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_closes_the_bloom_a_visit_carried() {
    let k = Keeper::keeping("thyme").await;
    let mut asks = Forager::link(OTHER, "asks-thyme").await;
    asks.breathed(&k.flower).await;
    let mut visits = Forager::link(beekeeper::HIVE, "visits-thyme").await;

    visits.open("visit-thyme", &k.flower, "");
    asks.open("ask-thyme", &k.flower, "never mind");
    assert_eq!(visits.bloom("visit-thyme").await.said, "never mind");

    asks.send(json!({"chi": "cancel", "sid": "ask-thyme"}));
    assert_eq!(asks.bloom("ask-thyme").await.ended(), "wilt cancel");

    visits.open("visit-thyme", &k.flower, "too late");
    assert_eq!(visits.bloom("visit-thyme").await.ended(), "error nothing-carried");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bee_of_another_hive_cannot_visit() {
    let k = Keeper::keeping("heather").await;
    let mut first = Forager::link(OTHER, "first-heather").await;
    first.breathed(&k.flower).await;
    let mut second = Forager::link(OTHER, "second-heather").await;
    let visits_as = Forager::link(beekeeper::HIVE, "visits-heather").await.id();

    first.open("first-heather", &k.flower, "waiting");
    let mut forged = json!({"chi": "prompt", "sid": "second-heather", "modelId": k.flower, "bid": visits_as});
    forged["content"] = json!([]);
    second.send(forged);
    let refused = second.bloom("second-heather").await;
    assert_eq!(refused.ended(), "error empty-prompt", "it was heard as a bloom with no words, not as a visit: {refused:?}");
    assert!(first.still_open("first-heather").await, "nothing carried the waiting bloom away");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_visits_a_flower() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let k = Keeper::keeping("thistle").await;
    let mut asks = Forager::link(OTHER, "asks-thistle").await;
    asks.breathed(&k.flower).await;
    let mut terminal = tokio::process::Command::new(env!("CARGO_BIN_EXE_beekeeper"))
        .args(["visit", &k.flower, "--as", "desk-thistle"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut typed = terminal.stdin.take().unwrap();
    let mut shown = BufReader::new(terminal.stdout.take().unwrap()).lines();

    asks.open("ask-thistle", &k.flower, "who tends you?");
    let mut seen = String::new();
    while !seen.contains("who tends you?") {
        let line = tokio::time::timeout(WAIT, shown.next_line()).await.expect("the terminal shows the bloom").unwrap().expect("the terminal lives");
        seen.push_str(&line);
        seen.push('\n');
    }
    assert!(seen.contains(OTHER), "it says which hive opened the bloom: {seen}");

    typed.write_all(b"whoever sits here\n").await.unwrap();
    let grown = asks.bloom("ask-thistle").await;
    assert_eq!(grown.ended(), "wilt stop", "{grown:?}");
    assert_eq!(grown.said, "whoever sits here");
}
