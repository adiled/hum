---
title: "thrum-core"
description: "the thrum in Rust: the range, the envelope, the views, and the helpers every node computes alike"
---

# thrum-core

> _the thrum in Rust: the range, the envelope, the views, and the helpers every node computes alike_

[`hum.thrum`](../hum.thrum) defines the thrum, and this crate is its
Rust reading. [`codegen`](../codegen) holds the two together: a build
warns, and CI fails, when the Rust and the file differ. humd, hum-thrum
and hum-nest all build on this crate, so each constant is written once.

## What's in it

| item | what it is |
|---|---|
| `Chi` | every chi in the range, kebab-case on serde |
| `Role`, `PetalKind`, `PulseKind`, `AdvisoryCode` | the kinds a field is drawn from |
| `Envelope`, `Tone` | what every tone carries, and a tone as loose JSON |
| the views (`PromptBody`, `UnfurlBody`, …) | one struct per chi's body, and one per shape |
| `THRUM_VERSION` | the `THRUM` line of `hum.thrum` |
| `sigil(sid)`, `rid()` | the handle of a line of blooms, the same on every humd, and a fresh echo key |
| `dusk_in`, `is_dusk`, `echo_for`, `now_ms` | small helpers over a tone |
| `WaneTracker` | the Lamport clock per sigil |
| `body_keys`, `envelope_keys`, `undeclared` | the declared keys of a chi, and the keys of a tone outside them |
| `bash_tool`, `BASH`, `SCENT` and their args | the thrum's own two tendrils |

A new chi, field or kind value starts in `hum.thrum`, and the Rust here
follows it ([codegen, Changing the
thrum](../codegen/README.md#changing-the-thrum)).

## Build a bee

A Rust bee speaks the thrum through [`hum-thrum`](../hum-thrum), hum's
client, with this crate for the names. The client enters the bee, signs
its hello, and reconnects when humd restarts.

```rust
use hum_thrum::{Bee, Event, Options};
use serde_json::json;
use thrum_core::{Chi, Role};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let opts = Options::new("my-hive", "main", Role::Nurse).hello(json!({ "models": ["my-model"] }));
    let mut bee = Bee::link(opts).await?;
    while let Some(event) = bee.next().await {
        let Event::Tone(tone) = event else { continue };
        if tone["chi"] == "prompt" {
            bee.send(json!({ "chi": Chi::Unfurl, "sid": tone["sid"], "petal": 0, "kind": "text", "text": "hello" }));
            bee.send(json!({ "chi": Chi::Wilt, "sid": tone["sid"], "reason": "stop" }));
        }
    }
    Ok(())
}
```

The hive `my-hive` must be installed on the humd the bee lands on
([hives, Build a hive](../hives/README.md#build-a-hive)). A nurse that
hosts cells builds on [`hum-nest`](../hum-nest) in place of this loop.

## Using it from outside the repo

Until the crates reach crates.io, git deps work:

```toml
[dependencies]
thrum-core = { git = "https://github.com/adiled/hum.git" }
hum-thrum = { git = "https://github.com/adiled/hum.git" }
```

## Version policy

`THRUM_VERSION` is versioned separately from the crate. A crate release
is a Rust event; a `THRUM_VERSION` bump is a wire event, and humd holds
a bee's hello to it ([THRUM.md, Versions](../THRUM.md#versions)).

| change | THRUM_VERSION bump |
|---|---|
| docstring tweaks, additive-optional fields | patch |
| new chi value, new required field with compat path | minor |
| removed chi, renamed chi, semantics changed | major |

## See also

- [`hum.thrum`](../hum.thrum): the thrum itself.
- [THRUM.md](../THRUM.md): what a party does with a tone.
- [`hum-thrum`](../hum-thrum): the client a bee speaks through.
- [`codegen`](../codegen): what holds this crate to the file.
- [`hives/`](../hives): the reference hives.
