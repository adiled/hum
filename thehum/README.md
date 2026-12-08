---
title: "thehum"
description: "the chi log a humd sustains: every tone it hears or sounds, signed, sequenced and hash-chained, recollected with what is missing named"
---

# thehum

> _the chi log a humd sustains: every tone it hears or sounds, signed,
> sequenced and hash-chained, recollected with what is missing named_

`thehum` is the sustained signal underneath a humd. A tone sounds once
and passes; thehum sustains it. Every tone the humd hears, from its
bees or from a peer, and every tone it sounds itself (breaths, echoes,
errors, advisories, refusals) is sustained as one signed, sequenced,
hash-chained line. A sustained tone names the bee that sounded it in
`bee`; a tone humd sounded itself leaves `bee` out.

## The architectural law

> _identities and config are local; everything else is the log._

The humd's signing key and its `hum.json` live on disk. State anyone
else might care about, such as what happened in a bloom, which bee
answered and which tendrils were reached, belongs in thehum. A humd
that opens thehum and replays it should come back as it was.

Today replay rebuilds one thing: the bees that said hello. The comb,
routing, revocations and advisories are still held in their own files
beside the log.

## One humd to a log

The humd that opens a log holds it through `humd.lock`. A second humd
opening the same directory is refused with `SustainedByAnotherHumd`,
and exits: a log has one humd. Only its owner
may enter the log's directory (mode 700): it holds every prompt whole.

## Sustaining

One writer thread owns the chain. It gives each tone the next `seq`,
links it to the tone before by `prev_hash`, signs it and writes it.
Tones handed in together are written as whole lines, one write per day
file, and synced once (`sync_each_batch`). Concurrent tones land one to a
line, on one chain.

The chain resumes from the log itself. On open, the newest tone on disk
is the tip, and a last line torn by a crash is sealed before the next
line is written.

| call | what it does |
|---|---|
| `sustain(&tone)` | hands a tone in and returns at once |
| `sustain_from(bee, &tone)` | the same, naming the bee that sounded it |
| `sustained(&tone).await` | hands a tone in and waits for its `seq` |
| `sustained_from(bee, &tone).await` | the same, naming the bee |
| `flush().await` | waits until every tone handed in is on disk |
| `tail()` | every tone as it is sustained |
| `range(humd, first)` | one humd's chain from a `seq` |
| `replay(handler)` | every sustained tone, in chain order |
| `enforce_retention()` | lets go of the days `hum.json` releases |

## A sustained tone

One JSON object per line: the tone whole, and its place in thehum.

```json
{
  "humd": "humd_<hex>",
  "seq": 102945,
  "ts_ms": 1719793480123,
  "bee": "<hid of the bee that sounded it>",
  "tone": { "chi": "prompt", "sid": "<HumId>", "rid": "<HumId>", "text": "…" },
  "prev_hash": "<sha256 of the tone before's canonical bytes>",
  "sig": "<ed25519 over this line's canonical bytes>"
}
```

| field | its place in thehum |
|---|---|
| `humd` | whose hum it is: the humd that sustained and signed it |
| `seq` | where in that humd's chain it sits |
| `ts_ms` | when it entered thehum |
| `bee` | who sounded it, when a bee did |
| `prev_hash` | what came just before it |
| `sig` | its humd's word that it is as it was signed |

The canonical bytes are the line as sorted-key JSON, its own `sig`
set aside. A `sig` inside the tone is signed like anything else. The first
tone of a chain has `seq` 1 and a `prev_hash` of zeros.

Lines sustained before these names carry the tone under `body`, the
humd under `author`, and copies of the tone's `chi`, `sid` and `rid`
beside it. They read back, verify and are chained onto exactly as they
were signed.

## Recollection

Hearing back reads past every flaw. `read::all(dir)` returns a
`HeardBack`: every tone it could read, sustained, and every other
line, muffled, with its file, line and why. A line holding two
tones glued together yields both.

`recollect(&heard, &keys)` sorts the sustained tones into one chain per
humd and names, for each chain:

| finding | meaning |
|---|---|
| gaps | seqs missing here, such as a lost day file or a humd that died. That is the real world, and recollection accepts it. |
| repeats | two different tones with the same `seq` |
| breaks | a tone whose `prev_hash` differs from the hash of every tone sustained at the `seq` before it. An empty `seq` before it makes that a gap. |
| altered | a tone whose signature fails verification: it was changed after it was signed. This is the only violation. |

A chain whose humd's key is missing is recollected on its hashes alone
(`signatures_checked: false`). `hum thehum verify` prints every finding
and fails only on an altered tone.

## Retention

A humd sustains every day by default. `hum.json` may let old days go:

```json
{ "thehum": { "letGoAfterDays": 90 } }
```

humd then lets go of day files older than that, once an hour. A day let
go is gone from the record for good.

## Across humds

The thrum's `backfill` asks a humd for one humd's chain from a `seq`,
and humd answers with one `backfill-event` per tone. Today a bee's
`backfill` is the one answered. One from a peer humd is dropped, and
a humd sustains a peer's tones only as tones it heard, so each humd
holds only its own chain.

## Determinism rule

Materialized state derives purely from what is sustained.

```text
handler(prior_state, sustained) -> next_state
```

A handler reads its two arguments and those alone: `now()`, `rand`, the
env and the filesystem stay outside it. The humd's `ts_ms` is the only
time source, set once when the tone is sustained and kept. Any humd
replaying the same tones arrives at the same state. Two humds
disagreeing on derived state sustain different tones; the code is the
same.

## Files

```
$XDG_STATE_HOME/hum/thehum/     mode 700
  2026-05-31.ndjson     one file per UTC day of ts_ms
  2026-05-30.ndjson
  …
  humd.lock             held by the one humd sustaining this log
```

## See also

- [`humd/`](../humd) sustains every tone it hears and sounds.
- `hum thehum` and `humctl thehum` hear it back.
- [THRUM.md](../THRUM.md) lists the chi values that ride the log.
- [`hum-identity/`](../hum-identity) holds `HumId` and the hid.
