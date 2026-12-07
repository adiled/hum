---
title: "find-the-nurse"
description: "the prompt names a model; the mesh decides which humd runs it"
---

# find-the-nurse

> _the prompt names a model; the mesh decides which humd runs it_

See `sim/tests/remote_discovery.rs` for the executable form.

## The setup

Trust tier **T3/T4** — federated or open mesh. Two humds, asymmetric
by kind rather than by capacity:

- **humd-L** — the laptop. Has a nestler attached and **an empty
  nest**: every model it is asked for lives elsewhere.
- **humd-S** — the server. Hosts a `claude-cli` nurse nest advertising
  `models: ["claude-opus-4-7"]`. It runs nestler-free; its role is
  purely to run work humd-L asks for.

humd-S has already advertised its nurse on `hum/hives/announce` when
that bee handshook with its own humd. humd-L subscribed at startup and
holds the manifest under humd-S's Hid.

## The happy path

1. A nestler on humd-L emits `chi:"prompt"` with a `modelId` and
   **`to` left out**. It names a model and leaves the machine to the
   mesh; humd-S is a stranger to it.
2. humd-L looks for a local nurse advertising that model and comes up
   empty. It consults the
   manifests it heard over gossip, keeps only humds still in
   `ens.peers()`, and picks one advertising a nurse for that model.
   Emits a `prompt.forward.remote` trace naming the chosen peer.
3. humd-L sets `to: <humd-S Hid>` and `from: <humd-L Hid>` and routes
   the tone. The session and the sigil stay humd-S's.
4. humd-S sees the prompt with `client_id == "ensemble"`, reads
   `from` as its `origin`, and runs its **own** local nurse selection —
   the same by-model lookup it would run for a local nestler.
5. The nurse emits `chi:"unfurl"` then `chi:"wilt"`. humd-S routes
   each one to `sid_origins[sid]` (humd-L) *and* broadcasts locally.
6. humd-L receives each tone with `client_id == "ensemble"`, matches on
   `sid`, and broadcasts onto its nestler's stream. The nestler sees
   `wilt` and the bloom closes.

## The failure modes

- **The model is beyond the mesh.** Local bees and advertised remotes
  all grow others. The
  nestler gets `chi:"error"` naming the model. If the caller was itself
  remote, that error is routed back to its origin, which would otherwise wait
  out its timeout.
- **The manifest outlived its peer.** Gossip is timestamp-free and a
  bee advertises only when it handshakes with its *own* humd, so a
  manifest can outlive the peer that made it reachable. Selection is
  gated on `ens.peers()`, and `PeerRemove` drops that humd's manifests,
  so selection stays among the living.
- **The peer dies between selection and route.** The forward fails and
  **falls through** to the error reply. It must answer — silence
  would hang the caller until its own timeout.
- **The peer reconnects.** A reconnect is the humd's alone: the bee's
  handshake with its own humd is long done, so its advert stays put. `PeerAdd`
  re-advertises what we already know, closing the window where a
  reachable humd stays out of sight.
- **Several humds could serve the model.** Selection is deterministic
  (sorted by Hid). Capacity-aware selection is `pick_overflow_peer`'s
  job; two mechanisms, deliberately kept apart here.

## The success criteria

- The nestler's tone leaves `to` out, and humd-S still grows the bloom.
- Exactly one `prompt.forward.remote` trace, naming the humd chosen.
- `chi:"wilt"` reaches the originating nestler on humd-L.
- Every reply carries `to: <humd-L Hid>` — the return path is explicit.
- With the discovery feed off the same tone yields
  `no nurse advertises model 'claude-opus-4-7'` in place of a `wilt`.

## What this scenario validates

- **Discovery feeding routing.** `hive_advertise` was already called on
  every bee handshake and `hive_discover` existed, called by tests
  alone. This is the path joining them to `Ensemble::route`.
- **The remote table is keyed by humd.** A bee's ensemble presence is
  its humd's; only its humd is dialable, so the Hid
  returned by discovery is the routing address and the bee is the value.
- **The return path was already load-bearing.** `from` parsing,
  `sid_origins`, and reply routing all predate this. Only the first hop
  was missing — which is why the fix is one branch.
- **Staleness discipline by peer set.** Manifests are clockless, so the
  peer set is the honest liveness signal, where a TTL would only guess.
- **A failed forward still answers.** Degrade to a real error,
  promptly.
