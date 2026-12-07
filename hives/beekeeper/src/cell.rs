use std::time::Duration;

use anyhow::Result;
use hum_thrum::{Bee, Event, Options};
use serde_json::{json, Value};
use thrum_core::Role;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::keeper::NOTHING_TO_GROW;
use crate::{HIVE, SOURCE, VERSION};

const RETRY_AFTER: Duration = Duration::from_secs(2);

enum Grew {
    Bloom { words: String, beside: Value },
    Nothing { code: String, message: String },
    Lost,
}

fn open(sid: &str, flower: &str, words: &str) -> Value {
    let mut tone = json!({ "chi": "prompt", "sid": sid, "modelId": flower });
    if !words.is_empty() {
        tone["content"] = json!([{ "kind": "text", "text": words }]);
    }
    tone
}

async fn next_bloom(bee: &mut Bee, sid: &str) -> Grew {
    let mut words = String::new();
    let mut beside = Value::Null;
    loop {
        match bee.next().await {
            Some(Event::Tone(tone)) if tone["sid"] == sid => match tone["chi"].as_str() {
                Some("unfurl") => {
                    words.push_str(tone["text"].as_str().unwrap_or(""));
                    if let Some(b) = tone.pointer(&format!("/ext/{HIVE}")) {
                        beside = b.clone();
                    }
                }
                Some("wilt") if tone["reason"] == "stop" => return Grew::Bloom { words, beside },
                Some("wilt") => return Grew::Lost,
                Some("error") => {
                    return Grew::Nothing {
                        code: tone["code"].as_str().unwrap_or("").to_string(),
                        message: tone["message"].as_str().unwrap_or("").to_string(),
                    };
                }
                _ => {}
            },
            Some(Event::Astray) => return Grew::Lost,
            Some(Event::Refused(why)) => {
                eprintln!("humd refused the bee: {why}");
                std::process::exit(3);
            }
            None => std::process::exit(1),
            _ => {}
        }
    }
}

fn show(words: &str, beside: &Value) -> String {
    let from = beside.get("hive").and_then(Value::as_str).unwrap_or("a bee");
    let hid = beside.get("bid").and_then(Value::as_str).unwrap_or("");
    let short: String = hid.chars().take(12).collect();
    let mut shown = format!("\n── {from} {short}\n");
    if let Some(first) = beside.get("systemPrompt").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        shown.push_str(&format!("   ({first})\n"));
    }
    shown.push_str(words);
    shown.push('\n');
    shown
}

pub async fn cell(label: &str, flower: &str) -> Result<()> {
    let sid = format!("{HIVE}-{label}-{flower}");
    let hello = json!({
        "version": VERSION,
        "propensity": { "statefulness": "stateless", "richness": "lean", "wire": "terminal" },
        "chis": ["hello", "prompt", "cancel", "unfurl", "wilt", "error"],
        "source": SOURCE,
    });
    let mut bee = Bee::link(Options::new(HIVE, label, Role::Forager).hello(hello)).await?;
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut out = tokio::io::stdout();
    out.write_all(format!("a cell for {flower}\n").as_bytes()).await?;
    let mut words = String::new();
    loop {
        bee.send(open(&sid, flower, &words));
        words.clear();
        match next_bloom(&mut bee, &sid).await {
            Grew::Bloom { words: asked, beside } => {
                out.write_all(show(&asked, &beside).as_bytes()).await?;
                while words.trim().is_empty() {
                    out.write_all(b"> ").await?;
                    out.flush().await?;
                    match lines.next_line().await? {
                        Some(line) => words = line,
                        None => return Ok(()),
                    }
                }
            }
            Grew::Nothing { code, message } if code == NOTHING_TO_GROW => {
                out.write_all(format!("\n── that bloom closed before these words reached it ({message})\n").as_bytes()).await?;
            }
            Grew::Nothing { code, message } => {
                out.write_all(format!("\n── {code}: {message}; waiting again\n").as_bytes()).await?;
                tokio::time::sleep(RETRY_AFTER).await;
            }
            Grew::Lost => tokio::time::sleep(RETRY_AFTER).await,
        }
    }
}
