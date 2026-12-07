---
title: "humd"
description: "The hum daemon. One per machine install. A coordination node: owns the thrum socket, admits bees, routes between them, joins the ensemble. Built as a binary for production and as a library so simulators and tests can spawn humds in-process."
---

# humd

> _the hum daemon as a binary, and the same boot path as a library so the sim can spawn many of them in one process._

A **humd** is the one process every other piece of hum talks to. Bees
say hello over the thrum socket, and peer humds dial in over the
ensemble's transports.

It is a coordination node. Admission, routing and gossip happen here;
inference happens in a hive. Cells live in the nests of the hives that
host them, and a nurse's claimed headroom tells humd where a prompt can
go.

The crate has two entry points over one `run` function:

- the **binary** `humd`, at `src/main.rs`, which the service manager runs;
- the **library** `humd::run(cfg, shutdown)`, at `src/lib.rs`, which
  [`sim`](../sim) calls to run many humds in one process and exercise
  the ensemble.

Tests and simulators reuse the wiring: they hand in a `DaemonConfig`
with the parts they want to swap ([DaemonConfig and
embedding](#daemonconfig-and-embedding)).

## Boot order

`humd::run` walks a fixed sequence:

1. **paths init** via `hum_paths::init()`, so every other crate that
   reaches for XDG paths agrees on what they resolve to (see
   [`hum-paths`](../hum-paths)).
2. **config validate**. `config::validate_or_exit()` rejects an invalid
   `hum.json` against `hum.schema.json` before any state is built. A
   broken config is a fatal start error: humd names the fault and exits.
3. **identity load**. `identity::load_or_mint_key()` reads
   `$XDG_STATE_HOME/hum/humd.key` (32 raw bytes, mode `0o600`) or mints
   and persists a fresh Ed25519 keypair on first boot.
4. **trackers**. `comb::Comb`, the metrics exporter
   (Prometheus on `humd.metricsAddr`).
5. **thehum**. The signed append-only chi log at
   `$XDG_STATE_HOME/hum/thehum/`. Every tone that crosses the daemon
   lands here as one NDJSON line, hash-chained to its predecessor.
6. **ensemble**. Build an `ensemble::Ensemble` from the persisted
   identity. Bring up iroh (production transport, NodeId pinned to
   `humd_key`), optionally bring up TCP if `humd.tcpListen` is set in
   `hum.json`. Walk `peers.json` and dial outbound. Detach an accept
   loop per transport.
7. **thrum**. Bind the unix socket at
   `$XDG_STATE_HOME/hum/thrum.sock`. Every bee connects here, whatever
   its role, and exchanges tones.
8. **wait for shutdown**. SIGTERM, SIGINT, or ctrl-c.

## Inspection surface

The binary itself takes three forms:

```bash
humd            # run daemon (default)
humd --version  # print "humd <ver> (thrum <wire ver>)"
humd --help     # print the surface above
```

The operator's CLI is [`hum`](../hum). It reads what humd writes to
disk: `RuntimeInfo`, `peers.json`, the thehum log. Live inspection
(`humd peers`, `humd drone`, `humd sessions`) comes once the daemon
exposes an RPC control socket on `cfg.http_path`, and `hum` will speak
to it too.

## Identity

A humd's `Hid` is `sha256(pubkey)`. The signing key persists at
`$XDG_STATE_HOME/hum/humd.key`. The same `HumdKey` is pinned to iroh's
`SecretKey` at transport bind time, so the QUIC-routed NodeId and the
mesh-level `Hid` derive from the same pubkey. Signed hellos verify
against that single identity.

`humd::read_key()` is the read-only loader for inspect tools; before
a key file exists it returns `Ok(None)` and leaves minting to boot.

## Transports

humd boots iroh by default (always tried). TCP is opt-in by setting
`humd.tcpListen` to a `host:port` in `hum.json`. Each transport's
inbound listener and outbound dial path live as sibling modules under
[`src/peer_transport/`](src/peer_transport):

```
src/peer_transport/
├─ mod.rs    surface doc, sub-module declarations
├─ iroh.rs   bind / dial_all / spawn_listener over QUIC + NAT punching
└─ tcp.rs    same shape, plain NDJSON over TCP, LAN / loopback use
```

Each accepted or dialed connection lands at `Ensemble::install`
(signed hello, sig-verified inbound), so the peer registry stays
transport-agnostic. The hints a remote peer would paste into its
`peers.json` to dial this humd back are written into
`RuntimeInfo.ensemble_addrs` on disk; `hum ensemble` reads them back.

## DaemonConfig and embedding

`DaemonConfig::from_env()` is the production defaults: the XDG paths, an
identity minted when absent, the thrum socket bound, metrics on
`humd.metricsAddr`. An embedder overrides the parts it needs:

| field | who sets it |
|-------|-------------|
| `thrum_override` | sim, to bypass socket binding |
| `ensemble` | sim, to install pre-wired `InMemoryEndpoint` peers |
| `hives` | sim, to install hives in memory |
| `bees` | sim, to enter bees in memory |
| `waneman` | sim, to share a `WaneTracker` across humds |
| `humd_key` | tests, to spawn ephemeral identities |
| `bootstrap_peers` | tests, to inject specific `peers.json` rows |

The library is what makes [`sim`](../sim) possible: many humds in one
process, each with its own `Ensemble`, partitioned and healed by the
test driver, all running the `run` the production binary runs.

## See also

- [`hum-paths`](../hum-paths): the XDG layout humd's filesystem state hangs from.
- [`ensemble`](../ensemble): the mesh humd plugs into. Transports, signed hello, peer registry, gossip, kad.
- `thrumd` (in `src/thrumd.rs`): the unix socket server humd hosts for local bees.
- [`thehum`](../thehum): the signed append-only chi log humd writes every tone into.
- [`sim`](../sim): the in-process multi-humd simulator, calls `humd::run` with overrides.
- [`hum`](../hum): the user-facing CLI that inspects and configures humd.
