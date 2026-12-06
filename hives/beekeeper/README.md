---
title: "beekeeper"
description: "a nurse with no cells of its own: it keeps flowers, and its cells come to it as blooms from its own hive"
---

# beekeeper

> _a nurse with no cells of its own: it keeps flowers, and its cells come to it as blooms from its own hive_

A nurse grows blooms in cells. A beekeeper has none. It keeps
**flowers**: a flower is a model the keeper claims by name, and any
forager can open a bloom on it. Its cells come from outside, as blooms:
a bloom opened on a flower by a bee entered under the beekeeper's own
hive is a cell for that flower.

## A flower, a cell, and the cross

A bloom opened on a flower stays open and waits. A cell crosses with the
oldest bloom waiting there: the cell's bloom grows the words the waiting
one opened with, and wilts. The next bloom opened on the cell's sid
brings the words the waiting bloom grows: they unfurl there, and it
wilts. That same bloom then waits, a cell again, for the bloom after.

```
a bee of another hive            the keeper              a bee of this hive
        │                            │                           │
        │ opens a bloom on `adil` ──►│  waits                    │
        │                            │◄── opens a bloom on `adil`, no words
        │                            │──► grows the waiting words, wilts
        │                            │                           │
        │                            │◄── opens the next, with words
        │◄── grows those words, wilts│  waits for the next bloom │
```

What the keeper holds to:

1. It adds nothing. The words a cell is given are the words the bloom
   opened with, and the words a bloom grows are the words its cell
   brought.
2. First opened, first grown. Blooms wait in the order they opened,
   cells in the order they came, and the oldest of each cross.
3. A cell brings what its own bloom grows, and no other. Two cells
   growing two blooms each answer their own.
4. A flower has room while a cell waits on it. The keeper claims as
   `headroom` the cells waiting with no bloom to grow, and pulses
   `cell-ready` as one arrives.
5. A cancel crosses. A cancelled bloom wilts with `reason: "cancel"`
   whether it was waiting or being grown, and the words its cell then
   brings break that cell's bloom off with `code: "nothing-to-grow"`.
6. A cell that opens with no words brings nothing. The first time it
   only waits; one that was growing a bloom sets it down at the front
   and takes it up again, which is how a cell that lost its place finds
   it.

## Which bloom is a cell

humd writes on every tone the bee that sounded it, the envelope's `bid`.
The keeper reads the entry of the bee that opened a bloom, and a bloom
from a bee entered under `beekeeper` is a cell. Every other bloom waits:
one with no `bid`, one from a bee entered under another hive, one from a
bee with no entry on the keeper's machine.

A bee becomes a cell by being entered under this hive as a forager:

```sh
hum bee enter --hive beekeeper --role forager --as mouth
```

and then opening blooms on the flower as any forager does.

## What a cell is given

The cell's bloom grows one text petal: the waiting bloom's text petals,
joined by a line break, or its `text`. Beside the words, on that first
unfurl, `ext.beekeeper` carries the rest as it came:

| key | what it is |
|---|---|
| `sid` | the waiting bloom's sid |
| `flower` | the flower it opened on |
| `bid` | the bee that opened it, as humd wrote it |
| `hive` | the hive that bee was entered under, when the keeper's machine has its entry |
| `systemPrompt` | the words it was given first, when it had any |
| `graft` | the blooms before it, when it carried any |

This first keeper carries words. A bloom that opened with no words
breaks off: `empty-prompt`, or `cannot-grow-on` when it meant to grow on
from its graft. Tools do not cross: a cell cannot reach a tendril of
the bloom it grows. How the bloom asked to be grown (`temperature`,
`season`, `frost` and the rest) is dropped.

## A terminal as a cell

```sh
beekeeper cell             # the first flower
beekeeper cell adil --as desk
```

It opens a bloom with no words and waits. Each bloom that reaches the
flower is printed with the hive and bee that opened it; the line typed
under it is what that bloom grows, and the terminal waits for the next.
Its sid is `beekeeper-<label>-<flower>`, so a terminal started again
takes up the bloom it was growing.

## Settings

| setting | what it is |
|---|---|
| `HUM_BEEKEEPER_FLOWERS` | the flowers to keep, comma separated |
| `flowers` in `$XDG_CONFIG_HOME/hum/hives/beekeeper.json` | the same, as a list, when the variable is unset |

With neither, the keeper keeps one flower, named after whoever runs it.

```sh
HUM_BEEKEEPER_FLOWERS=adil hum hive hives/beekeeper install
```

## Propensity

| statefulness | richness | wire shape | hides |
|---|---|---|---|
| stateless | lean | `beekeeper` | tools, sampling, everything but words |

The nurse speaks `hello`, `prompt`, `cancel`, `unfurl`, `wilt`, `error`
and `pulse`.

## What it does not do yet

- A cell comes from a bee entered on the keeper's own machine. A bee on
  a peer humd has no entry here, so its blooms wait.
- A bloom whose forager disconnected still waits, and what its cell
  brings reaches no one.
- A bloom waits as long as it takes. A forager with little patience
  cancels first, and the keeper has no say in that.
- Blooms and cells are kept in memory: the keeper starting again, or
  humd going away, loses the ones open.

## Tests

```sh
cargo test
```

`src/keeper.rs` holds the keeper whole, with no thrum, and its tests.
`tests/cross.rs` runs a humd, the keeper as its own process, a bee of
another hive opening blooms, and a bee of this hive as its cell.
