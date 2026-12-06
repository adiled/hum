mod common;

use common::*;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn a_bloom_opened_by_one_bee_is_grown_by_another_s_cell() {
    let k = Keeper::keeping("clover").await;
    let mut asks = Forager::link(OTHER, "asks-clover").await;
    asks.breathed(&k.flower).await;
    let mut cell = Forager::link(beekeeper::HIVE, "cells-clover").await;

    asks.send(json!({"chi": "prompt", "sid": "ask-clover", "modelId": k.flower, "systemPrompt": "be brief",
                     "content": [{"kind": "text", "text": "what is in flower?"}]}));
    assert!(asks.still_open("ask-clover").await, "a bloom with no cell stays open and waits");

    cell.open("cell-clover", &k.flower, "");
    let carried = cell.bloom("cell-clover").await;
    assert_eq!(carried.ended(), "wilt stop", "{carried:?}");
    assert_eq!(carried.said, "what is in flower?", "the keeper adds no words");
    let beside = &carried.ext[beekeeper::HIVE];
    assert_eq!(beside["sid"], "ask-clover", "{carried:?}");
    assert_eq!(beside["systemPrompt"], "be brief", "{carried:?}");
    assert_eq!(beside["bid"], asks.id(), "humd says who opened it: {carried:?}");
    assert_eq!(beside["hive"], OTHER, "{carried:?}");

    cell.open("cell-clover", &k.flower, "the clover is");
    let grown = asks.bloom("ask-clover").await;
    assert_eq!(grown.ended(), "wilt stop", "{grown:?}");
    assert_eq!(grown.said, "the clover is");

    asks.open("ask-clover", &k.flower, "and after it?");
    let next = cell.bloom("cell-clover").await;
    assert_eq!(next.said, "and after it?", "the cell that brought an answer was waiting for the next bloom");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_closes_the_bloom_a_cell_was_growing() {
    let k = Keeper::keeping("thyme").await;
    let mut asks = Forager::link(OTHER, "asks-thyme").await;
    asks.breathed(&k.flower).await;
    let mut cell = Forager::link(beekeeper::HIVE, "cell-thyme").await;

    cell.open("cell-thyme", &k.flower, "");
    asks.open("ask-thyme", &k.flower, "never mind");
    assert_eq!(cell.bloom("cell-thyme").await.said, "never mind");

    asks.send(json!({"chi": "cancel", "sid": "ask-thyme"}));
    assert_eq!(asks.bloom("ask-thyme").await.ended(), "wilt cancel");

    cell.open("cell-thyme", &k.flower, "too late");
    assert_eq!(cell.bloom("cell-thyme").await.ended(), "error nothing-to-grow");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bee_of_another_hive_is_no_cell() {
    let k = Keeper::keeping("heather").await;
    let mut first = Forager::link(OTHER, "first-heather").await;
    first.breathed(&k.flower).await;
    let mut second = Forager::link(OTHER, "second-heather").await;
    let cell_as = Forager::link(beekeeper::HIVE, "cell-heather").await.id();

    first.open("first-heather", &k.flower, "waiting");
    let mut forged = json!({"chi": "prompt", "sid": "second-heather", "modelId": k.flower, "bid": cell_as});
    forged["content"] = json!([]);
    second.send(forged);
    let refused = second.bloom("second-heather").await;
    assert_eq!(refused.ended(), "error empty-prompt", "it was heard as a bloom with no words, not as a cell: {refused:?}");
    assert!(first.still_open("first-heather").await, "nothing carried the waiting bloom away");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_is_a_cell_for_a_flower() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let k = Keeper::keeping("thistle").await;
    let mut asks = Forager::link(OTHER, "asks-thistle").await;
    asks.breathed(&k.flower).await;
    let mut terminal = tokio::process::Command::new(env!("CARGO_BIN_EXE_beekeeper"))
        .args(["cell", &k.flower, "--as", "desk-thistle"])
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

#[tokio::test(flavor = "multi_thread")]
async fn a_bloom_whose_cell_left_is_grown_by_the_next_cell() {
    let k = Keeper::keeping("sage").await;
    let mut asks = Forager::link(OTHER, "asks-sage").await;
    asks.breathed(&k.flower).await;
    let mut first = Forager::link(beekeeper::HIVE, "first-sage").await;
    first.open("first-sage", &k.flower, "");
    asks.open("ask-sage", &k.flower, "still there?");
    assert_eq!(first.bloom("first-sage").await.said, "still there?");

    first.open("first-sage", &k.flower, "");
    assert_eq!(first.bloom("first-sage").await.said, "still there?", "a cell that opens with no words is shown its bloom again");
    first.send(json!({"chi": "cancel", "sid": "first-sage"}));

    let mut second = Forager::link(beekeeper::HIVE, "second-sage").await;
    second.open("second-sage", &k.flower, "");
    assert_eq!(second.bloom("second-sage").await.said, "still there?");
    second.open("second-sage", &k.flower, "here");
    let grown = asks.bloom("ask-sage").await;
    assert_eq!(grown.ended(), "wilt stop", "{grown:?}");
    assert_eq!(grown.said, "here");
}
