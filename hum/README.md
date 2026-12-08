---
title: "hum"
description: "The user-facing operator CLI. Status, logs, hive lifecycle, bee lifecycle, thehum inspection, mesh state."
---

# hum

> _the operator's hands on a running humd. Status, logs, hives, bees, the chi log, the mesh._

[`humd`](../humd) runs the daemon; `hum` is what the operator types. It
shows what humd is doing, edits its peers, installs hives, enters and
exits bees, and reads back the chi log.

```bash
hum                          # one-line summary
hum status                   # daemon binary, identity, config, socket (paths only)
hum logs [-n LINES]          # tail recent daemon logs (journald or files)
hum doctor                   # one-shot full diagnostic for bug reports
hum ensemble                 # show identity, reach hints, configured peers
hum ensemble peer add <id> --hint <X> [--alias <name>]
hum ensemble peer rm  <id|alias>
hum hive --list              # the catalogue, and what is installed here
hum hive <ref> install       # teach this humd a hive (runs its hive-install)
hum hive <ref> uninstall     # forget it
hum bee --list               # bees entered here, and which have nestled
hum bee enter --hive <hive> --role <role> [--as <label>]  # sign a bee in; prints its id
hum bee <id> exit|reenter
hum comb [hive]              # the comb: lifetime measures
hum thehum status|tail|range|verify|replay
hum uninstall                # stop + remove binary (state preserved)
hum update [--force]         # check upstream release, self-update
```

## It reads the disk

Every `hum` subcommand today reads what humd has written to disk, in
place of asking the running daemon.

So every subcommand runs with humd stopped. `hum status`, `hum ensemble`
and `hum thehum verify` all work post-mortem and across upgrades, and
show the same state with the daemon up or down.

And live mesh state is still out of reach: which peers completed signed
hellos, what `learned_caps` the ensemble drainer has on each peer, the
current kad routing table, in-flight blooms. That lives in the running
`Arc<Ensemble>` and needs an admin RPC into the daemon. Today `hum
ensemble` shows the inputs: identity, peers.json, and reach hints from
`RuntimeInfo`. The outputs, `connected`, `caps` and `kad table`, come
with that RPC.

## Subcommands

### `status`
Daemon binary path, version, identity location, peers.json location,
hum.json location, thrum socket existence. All paths come from
[`hum-paths`](../hum-paths). Read-only.

### `logs`
Cross-platform tail. On Linux, `journalctl --user -u hum`. On macos
and others, tails `~/.local/share/hum/log/*.log`. Subset selection via
`-n`.

### `doctor`
One-shot full dump for bug reports: versions, config, env, the
`claude` binary status, every bee and service state, recent daemon
logs and nurse logs with warnings highlighted. Run it first; paste
the output into a github issue.

### `ensemble`
Inspect or edit on-disk peer-mesh state.

| invocation | effect |
|------------|--------|
| `hum ensemble` | print `me` (humd_id), `reach` (paste these into a peer's peers.json), `peers` (configured) |
| `hum ensemble peer add <humd_id> --hint <X> [--hint <Y>] [--alias <name>]` | append entry to peers.json (atomic), idempotent (replaces same humd_id) |
| `hum ensemble peer rm <humd_id|alias>` | drop matching entries |

Hints are wire-shaped strings: `tcp:host:port`, `iroh:<64-hex>`,
`iroh-ip:<sockaddr>`, `iroh-relay:<url>`. An `iroh:` hint alone reaches
a humd anywhere, through the n0 relay mesh; `iroh-ip:` and
`iroh-relay:` are shortcuts to it. The `reach` field of `hum ensemble`
is exactly what a remote peer pastes in.

### `hive`
Hives are the kinds this humd understands. A directory with an
`Orchfile` is a hive. `hum hive --list` shows the catalogue (`hives/`),
what is installed here, and how many bees each has entered. `hum hive
<ref> install` resolves the ref (bundled name, local path, or github
tree URL), records the hive at `~/.config/hum/hives.d/<hive>.orch`, and
runs its `hive-install` unit if it declares one, with `HUM_SRC`,
`HUM_HIVE`, and `hum` on its `PATH`, so the unit can enter bees and start
whatever it runs. A failed unit takes the record back. `hum hive <ref>
uninstall` forgets the hive; what the hive started is its own to stop.

### `bee`
Bees are the participants humd hears from. A bee signs its hello with a key its hive
entered. `hum bee enter --hive <hive> --role <role> --as <label>` signs one in under
the hive and prints its id: the same bee every time for one label, so a
process can enter itself at each start and a runtime can hold one bee per
requester. Whatever acts as the bee signs its hello with the key. `hum bee
<id> exit` signs it out, so humd refuses its next hello, and `reenter`
signs it back in. `hum bee --list` shows every entered bee and whether
it has nestled. Starting a process is the hive's to do.

### `thehum`
The chi log this humd sustains: every tone its bees sounded, every tone
it heard from a peer, every tone it sounded itself.

| verb | effect |
|------|--------|
| `status` | what thehum sustains: day files, tones, muffled lines, each chain's seq span |
| `tail [-n N]` | the newest sustained tones (default 20) |
| `range --humd <hid> --from <seq> [--to <seq>]` | one humd's chain, by seq, with the bee that sounded each tone |
| `verify` | recollect: name every gap, repeat and break; fail only on a tone whose signature fails verification |
| `replay` | count the sustained tones, by chi |

The chi log is the authoritative record of what crossed the daemon.
Verify it after a crash or a migration, before trusting derived state.

### `comb`
humd's ledger of what crossed it, from `comb.json`: how many
tones of each chi, and nectar — tokens in, tokens out, cache reads —
per hive. `hum comb` shows the whole comb; `hum comb claude-cli` shows
one hive. The measure is written by the daemon, so it is the daemon's
own observation.

### `uninstall`
Stops the service via the service manager and removes the `humd`
binary. State on disk (identity, peers.json, thehum log) is
deliberately preserved so re-installing later picks up the same
identity and the same peer relationships.

### `update`
Checks `github.com/adiled/hum/releases/latest`, compares to the local
version, and (if newer or `--force`) re-runs the canonical installer
which atomically bounces the service.

## Auto-completion

The CLI is built on clap, whose completion machinery can generate a
script for your shell. A `hum completion <shell>` that emits it is still
to come.

## See also

- [`humd`](../humd): the daemon `hum` operates on.
- [`hum-paths`](../hum-paths): everything path-shaped flows through here.
- [`ensemble`](../ensemble): the mesh `hum ensemble` reflects (today, via on-disk artifacts).
- [`thehum`](../thehum): the chi log `hum thehum` inspects.
