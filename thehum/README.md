---
title: "thehum"
description: "the chi log a humd keeps: every tone it hears or sounds, signed, sequenced and hash-chained, recollected with what is missing named"
---

# thehum

> _the chi log a humd keeps: every tone it hears or sounds, signed,
> sequenced and hash-chained, recollected with what is missing named_

`thehum` is the record of the thrum as one humd lived it. Every tone
the humd hears, from its bees or from a peer, and every tone it sounds
itself (breaths, echoes, errors, advisories, refusals) is kept as one
signed, sequenced, hash-chained line. A kept event names the bee that
sounded the tone in `bee`. A tone humd sounded itself names none.

## The architectural law

> _identities and config are local; everything else is the log._

The humd's signing key and its `hum.json` live on disk. State anyone
else might care about, such as what happened in a bloom, which bee
answered and which tendrils were reached, belongs in the log. A humd
that opens its log and replays it should come back as it was.

Today replay rebuilds one thing: the bees that said hello. The comb,
routing, revocations and advisories are still kept in their own files
beside the log.

## One humd to a log

The humd that opens a log holds it through `keeper.lock`. A second humd
opening the same directory is refused with `HeldByAnotherHumd`, and
humd will not run beside the humd that holds it.

## Keeping

One writer thread owns the chain. It gives each tone the next `seq`,
links it to the event before by `prev_hash`, signs it and writes it.
Tones handed in together are written as whole lines, one write per day
file, and synced once (`sync_each_batch`). Concurrent tones never fork
the chain or share a line.

The chain resumes from the log itself. On open, the newest event on
disk is the tip, and a last line torn by a crash is sealed before the
next line is written.

| call | what it does |
|---|---|
| `keep(&tone)` | hands a tone in and returns at once |
| `keep_from(bee, &tone)` | the same, naming the bee that sounded it |
| `kept(&tone).await` | hands a tone in and waits for its `seq` |
| `kept_from(bee, &tone).await` | the same, naming the bee |
| `flush().await` | waits until every tone handed in is on disk |
| `tail()` | every event as it is kept |
| `range(author, first)` | one author's chain from a `seq` |
| `replay(handler)` | every event held, in chain order |
| `enforce_retention()` | lets go of what the mode need not hold |

## Event shape

One JSON object per line. `body` is the tone whole. `chi`, `sid` and
`rid` are lifted from it, and a tone without a `rid` is given one.

```json
{
  "chi": "prompt",
  "sid": "<HumId>",
  "rid": "<HumId>",
  "body": { "chi": "prompt", "sid": "<HumId>", "rid": "<HumId>", "text": "…" },
  "bee": "<hid of the bee that sounded it>",
  "author": "humd_<hex>",
  "seq": 102945,
  "ts_ms": 1719793480123,
  "prev_hash": "<sha256 of the previous event's canonical bytes>",
  "sig": "<ed25519 over this event's canonical bytes>"
}
```

The canonical bytes are the event as sorted-key JSON without `sig`.
The first event of a chain has `seq` 1 and a `prev_hash` of zeros.

## Recollection

Reading back never stops at a flaw. `read::read_all_held(dir)` returns
every event it could read and lists each line it could not, with its
file, line and why. A line holding two events glued together yields
both.

`recollect(&held, &keys)` sorts the events into one chain per author
and names, for each chain:

| finding | meaning |
|---|---|
| gaps | seqs not held, such as a lost day file or a humd that died. That is the real world, not a violation. |
| repeats | two different events with the same `seq` |
| breaks | an event whose `prev_hash` is not the hash of any event held at the `seq` before it. When no event is held there, that is a gap, not a break. |
| altered | an event whose signature no longer holds: it was changed after it was signed. This is the only violation. |

A chain whose author's key is not given is recollected unchecked
(`signatures_checked: false`). `hum thehum verify` prints every finding
and fails only on an altered event.

## Retention

| mode | what disk holds |
|---|---|
| **archive** (default) | every day file |
| **rolling** | day files within the last `days` (default 30) |

humd lets go of what the mode need not hold once an hour. humd opens
its log with the defaults, since `hum.json` has no thehum section yet,
so every humd today keeps an archive.

## Across humds

The thrum's `backfill` asks a humd for one author's chain from a `seq`,
and humd answers with one `backfill-event` per event. Today only a
bee's `backfill` is answered. One from a peer humd is answered to no
one, and a humd keeps nothing it is sent, so each humd holds only its
own chain.

## Determinism rule

Materialized state derives purely from event content.

```text
handler(prior_state, event) -> next_state
```

No `now()`, no `rand`, no env reads, no filesystem peeks. The author's
`ts_ms` is the only time source, set once when the event is kept and
never re-derived. Any humd replaying the same events arrives at the
same state. Two humds disagreeing on derived state hold different
events, not different code.

## Files

```
$XDG_STATE_HOME/hum/thehum/
  2026-05-31.ndjson     one file per UTC day of ts_ms
  2026-05-30.ndjson
  …
  keeper.lock           held by the one humd keeping this log
```

## See also

- [`humd/`](../humd) keeps every tone it hears and sounds.
- `hum thehum` and `humctl thehum` read it back.
- [THRUM.md](../THRUM.md) lists the chi values that ride the log.
- [`hum-identity/`](../hum-identity) holds `HumId` and the hid.
