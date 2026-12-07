---
title: "Glossary"
description: "The biodiverse register hum thinks in. Names carry meaning beyond function."
---

# Glossary

This page is a quick lookup of every word that appears in the hum
codebase as a load-bearing term. Names are chosen so they *feel* like
the thing, so readers and writers share the same mental model.

## The thrum

| term | meaning |
|---|---|
| **thrum** | the hum-native vibration protocol, carrying tones across a range of `chi`. Defined in [`hum.thrum`](./hum.thrum) and specified in [THRUM.md](./THRUM.md); the NDJSON socket between humd and a bee is one medium it travels. |
| **tone** | one vibration on the thrum: the envelope, plus the body its chi declares. |
| **chi** | the tone's discriminator: `prompt`, `unfurl`, `wilt`, `gossip-publish`, … |
| **chis** | the *list* of chi values a bee speaks, advertised in its hello. |
| **range** | every chi a tone may carry, each saying who sounds it, who hears it, and whether it crosses humds. |
| **pattern** | a figure tones make together: an attunement, a bloom, a tendril. |
| **attunement** | a bee's hello, and humd's verdict on it: a breath admits the bee, an echo with `ok: false` refuses it. |
| **law** | what every node does with any tone, in any medium: drop it past dusk, hear a mid once, merge wane by max, carry unknown fields whole, advise on undeclared keys. |
| **medium** | what carries a tone whole, as it is: the stream (NDJSON on a socket, TCP, TLS or iroh), the link, a message. |
| **link** | `hum bee link`, hum's client as a process, which a bee in any language speaks to over two pipes. It signs the hello, reconnects, and checks every tone against the thrum. |

## The envelope

What every tone carries, whatever its chi.

| term | meaning |
|---|---|
| **rid** | the echo key: an echo, or a reply, carries the rid of what it answers. Dedup is the mid's work. |
| **sid** | the line of blooms a tone belongs to, the string its sigil is drawn from. The forager picks it. |
| **sigil** | what ties a run of blooms together: the first 12 hex digits of a sha256 over their `sid`, the same on every humd. |
| **wane** | a Lamport clock per line of blooms. humd advances it each time it hands one of the line's prompts to a nurse, and humds that were parted merge theirs by max (`wane-sync`). |
| **dusk** | absolute ms expiry on a tone. Past dusk, drop. |
| **mid** | the at-most-once claim: an id the originator mints once, which a receiver dispatches once. Absent, the tone is heard every time it is sent. |
| **ext** | a bee's own data on a tone, under its own key, carried untouched. |
| **bid** | the bee that sounded a tone, by its hid. humd writes it on every tone it carries from a bee, and replaces whatever a bee wrote there. |

## Keeping in step

The tones humd and a bee keep each other in step with.

| term | meaning |
|---|---|
| **breath** | humd accepting a hello, and keeping the bee in step. A forager's breath says what it can reach, breathed again when that changes. |
| **echo** | the acknowledgement of a tone, carrying its rid; with `ok: false` it is a refusal. An echo ends the exchange. |
| **pulse** | a moment in a cell's life, with the nurse's headroom after it. |
| **advisory** | what the thrum tells a bee to fix while still admitting it: a `log` tone whose `fields.advisory` is the code. |

## Hives and bees

| term | meaning |
|---|---|
| **hive** | the *kind*. A directory with an `Orchfile` is a hive, and that is the whole test; what it takes to be a bee of it is the hive's own business. Running and sounding are its bees' work. `claude-cli` is a hive; `openai-server` is a hive; `paid-oracle` is a hive. |
| **hive installation** | teaching a humd a kind (`hum hive <ref> install`). It records the hive on that humd and runs the hive's `hive-install` unit, if it has one; everything else the hive runs is its own business. A humd understands a bee through a hive installed there, and routes to a remote bee only of a kind it was taught. |
| **bee** | a *participant*. A bee is a key: its `hid` is `bee_<sha256(pubkey)>`, filed at `bees/<hid>.key`. Whatever signs a hello with that key is the bee, be it a process its hive started, a runtime hosting many bees, or a service on a phone. The hello names the `hive` it belongs to, and the bee does the one [role](#roles) it was entered for. |
| **entering** | a hive signing a bee in (`hum bee enter --hive <hive> --as <label> --role <role>`), minting its key and recording it under the hive by a label the hive knows it by, with the role it plays, so the same label is always the same bee. humd admits only a hello signed by an entered key, under the hive and role it entered. Starting a process is the hive's to do. |
| **exiting** | a hive signing a bee out: humd refuses its next hello. |
| **reentering** | a hive signing an exited bee back in. |
| **nestler** | a bee between its hello and the breath that admits it. |
| **nestled** | a bee a breath has admitted, sounding and hearing what its role says for the rest of the connection. |
| **propensity** | where a bee sits on three axes, statefulness, richness and wire, declared in its hello. humd carries it in the bee's manifest. |

These stack as: **hive** = kind, installed on a humd; **bee** = a
participant the humd understands through its hive; **role** = the one job
that bee does; **nestler** and **nestled** = states of that same bee.
Nestler arrives, nestled inhabits: same actor, two phases.

## Roles

A bee does one job. So does a honeybee: it moves to another as its
body changes, over days. The jobs
are those of a colony's workers, and **worker** is the caste they all
belong to. A bee's role is set when its hive enters it and changes only
by entering it again, and the new role starts from its own grants
alone.

| term | meaning |
|---|---|
| **forager** | the bee that prompts. It brings the outside world into the thrum, an HTTP / gRPC / SMS / stdio surface, and opens blooms. A tendril for a tool it put on its prompt reaches back to it. |
| **nurse** | grows blooms in its cells. It claims the models it serves and its headroom, takes `chi:"prompt"` and answers with `chi:"unfurl"`s and a `chi:"wilt"`, reaching tendrils for its cells. All inference is nursing, and what it makes is words. |
| **builder** | changes the world. It works the host it is on, running what a bloom composes there: a shell (`bash`) today, anything executable in time. A bloom says where it builds with its `cwd`, `hum://<humdid>/<path>` (`hum:///<path>` for the bee's own humd), and `hum://<humdid>` alone starts the shell in the home directory of that host. A bloom that leaves `cwd` out builds at its forager's humd's home, and only when the forager `builds`. |
| **attendant** | serves the tools it offers, fixed and named, and those alone, whether they read the world or change it. The scents of the models it names are among them. The line with a builder is who writes what runs: on a builder the bloom does, on an attendant the attendant does. |

## humd

| term | meaning |
|---|---|
| **humd** | the daemon process, one per machine install, and hum's kernel. A coordination node: it admits bees, routes between them and gossips with its peers. Cells live in the nests of nurses. |
| **hid** | who a party is: the sha256 of its Ed25519 public key, prefixed by what it is, `bee_` for a bee and `humd_` for a humd. A tone crossing humds names them by hid in `from` and `to`. |
| **thehum** | the chi log a humd sustains: every tone it hears or sounds, signed, sequenced and hash-chained into the humd's own chain. A bee reads a chain back with a `backfill`, one `backfill-event` per tone. |

## The nest

Where a nurse's cells live.

| term | meaning |
|---|---|
| **nest** | the cells a nurse hosts and the blooms waiting for one. It has room for so many cells (`maxCells`), and the nurse's headroom comes from that. A hive turns it on by building its nurse on hum-nest, and sets it in the `nest` section of its `hives/<hive>.json`. |
| **cell** | the compute itself, in a nurse's nest: where a `chi:"prompt"` grows into `chi:"unfurl"`s and a `chi:"wilt"`. A cell is empty or has a bloom in it. It has a model, and it is kept for one sid, whose blooms alone grow in it, or **open**, and any bloom of its model grows there, one at a time. The cell is where the hive meets the flower: a comb is made of cells, and so is every plant. |
| **raise** | a nurse making a cell for a bloom still waiting for one, from an egg, when its nest asks. A cell may also come to a nest of its own accord. |
| **egg** | what a nest hands its nurse to raise a cell from: the sid, the model, where the bloom builds, the cell's bounds, and the prompt. |
| **headroom** | how many more blooms a nurse has a cell for, which it claims on its hello and on each cell pulse: its empty cells, and the cells it may still raise. humd sends a prompt to a nurse with room, here or on a peer, and a bloom that reaches a full nest waits there. |
| **bounds** | what a nest holds a cell to when the cell runs on a machine: how long it may sit idle once its tendrils have all returned (`idleMs`), how long it may live (`wallClockMs`), and what its process may take (`rssBytes`, `fdCount`, `cpuSecs`, `nice`). The machine's terms are kept here alone. An open cell is outside them. |
| **brood** | a cell coming from cold to ready. Once brooded it accepts prompts, and its nurse pulses `cell-ready` with its id, model and tools. |

## The bloom

| term | meaning |
|---|---|
| **bloom** | one turn of conversation. Opens with a `prompt`, grows by `unfurl`s, and closes with a `wilt`, or breaks off with an `error`; a `cancel` closes it early. |
| **unfurl** | a petal growing, one tone at a time, until it is closed. |
| **wilt** | the bloom closing. It carries the bloom's nectar. |
| **graft** | the blooms before a prompt, carried on it for a cell new to them, as a grown branch is joined to new roots and grows on as one plant. |
| **scout** | a subagent a cell sends out from its bloom to explore (`scout`), which comes back with what it found (`scout-result`). |

## The beekeeper

| term | meaning |
|---|---|
| **beekeeper** | a nurse that keeps flowers. Its cells come to it as blooms from bees of its own hive, and are open cells in its nest. |
| **flower** | a model a beekeeper keeps. A bloom opened on it stays open and waits for a cell. |
| **cross** | a beekeeper's cell meeting the oldest bloom waiting on its flower: the cell's bloom grows the words the waiting one opened with, and the cell's next bloom brings the words the waiting one grows. |

## How a bloom grows

Said on its prompt.

| term | meaning |
|---|---|
| **temperature** | how warm the sampling is. |
| **prune** | the unlikely tail, cut. |
| **season** | how many tokens the bloom may grow. |
| **frost** | the strings at which it stops. |
| **seed** | a number that makes a bloom grow the same when it is grown again. |
| **trellis** | the shape it grows along: a schema, or `"json"`. |
| **tendrils** | how it reaches its tendrils: which it may reach, and whether several at once. |
| **sepal** | how much the cell reasons first. The reasoning itself comes back as a sepal [petal](#petals). |
| **scion** | the text after it, which it grows to join, as a scion grafted above grows into the stock. |

## Petals

| term | meaning |
|---|---|
| **petal** | one unit of content. Its kind says which: text, tendril, grasp, pollen, sepal, waggle, thorn, brix, bouquet. |
| **text** | words. |
| **grasp** | what a tendril came back with. |
| **pollen** | media carried as a petal: one grain. |
| **grain** | one piece of image, audio or file: its media type, and its bytes inline or a url to fetch them. |
| **sepal** | the cell's reasoning, wrapped around the bloom before it opens. |
| **propolis** | the seal on a sepal, so the reasoning carries into the next bloom. |
| **waggle** | where a petal's words came from, as a dance points to a source. |
| **thorn** | the cell declining, or a filter acting. |
| **brix** | how likely each token was, as sugar is read in nectar. |
| **bouquet** | several candidate petals gathered for one prompt. |
| **sap** | a tendril's input as it is assembled; it grows in an unfurl. |

## Tendrils

| term | meaning |
|---|---|
| **tendril** | a brokered tool call. It reaches across the thrum for execution (`tendril-reach`), may carry what it grasps on its way (`tendril-meta`), and comes back with what it grasped (`tendril-result`). A `cancel` under its `callId` lets it go early. |
| **bash** | the thrum's own shell tendril, served by a builder where the bloom builds. |
| **scent** | where a text sits among others: numbers near the scents of texts that mean alike, as a bee knows one flower from another by its smell. Distilling one is a tool call, served by an attendant through the thrum's `scent` tendril. |

## Ensemble

| term | meaning |
|---|---|
| **ensemble** | the mesh of cooperating humds. |
| **gossip** | a tone a humd fans to every peer, and each to every other, heard once by its `msg_id`. How a hive's announcements and the rest of the mesh's news travel. |
| **attach** | a forager joining a sid as an observer, on this humd or another: the tones of the sid's blooms then come to it too. |
| **detach** | the observer stopping. |

## Observation

| term | meaning |
|---|---|
| **drone** | humd's sentinel over a line of blooms. It reads heartbeats, pending echoes and wane, and judges the line ok, drifting or dead. It is built in humd and still to be wired to the tones: humd receives `drone` and `drone-retrofit` and sets them aside. |

## Measure

| term | meaning |
|---|---|
| **comb** | humd's ledger of what crossed it, as lifetime counters: tones per chi (`chi:wilt`), the work of each hive (`hive:claude-cli:chi:wilt`), and nectar, in all and per hive. Only humd writes the comb, so the measure is the kernel's own observation. |
| **nectar** | what a bloom took: tokens in and out, cache reads and writes. It rides on the bloom's wilt, and the comb sums it in all (`nectar:in`) and per hive (`hive:claude-cli:nectar:in`). |

## Reserved

Words kept for what the hum grows next.

| term | meaning |
|---|---|
| **receiver** | the bee that makes honey, turning what blooms yield into lasting value. Inference only makes nectar. |
| **honey** | the lasting value a receiver makes from nectar. |
| **species** | mason, carpenter, bumble and the rest, kept for a future of their own. |
