---
title: "beekeeper"
description: "a nurse that keeps flowers: its cells come to it as blooms from its own hive"
---

# beekeeper

> _a nurse that keeps flowers: its cells come to it as blooms from its own hive_

A nurse grows blooms in cells of its own. A beekeeper keeps
**flowers**: a flower is a model the keeper claims by name, and any
forager can open a bloom on it. Its cells come from outside, as blooms:
a bloom opened on a flower by a bee entered under the beekeeper's own
hive is a cell for that flower: an open cell in the keeper's nest.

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
        │                            │◄── opens an empty bloom on `adil`
        │                            │──► grows the waiting words, wilts
        │                            │                           │
        │                            │◄── opens the next, with words
        │◄── grows those words, wilts│  waits for the next bloom │
```

What the keeper holds to:

1. Words cross as they came. The words a cell is given are the words the bloom
   opened with, and the words a bloom grows are the words its cell
   brought.
2. First opened, first grown. Blooms wait in the order they opened,
   cells in the order they emptied, and the oldest of each cross.
   Blooms of one sid grow one after another.
3. A cell brings what its own bloom grows. Two cells
   with a bloom in each answer their own.
4. A flower has room while a cell waits on it. The keeper claims as
   `headroom` its empty cells, of all it holds, and pulses
   `cell-ready` as one arrives. With its cells all away
   its room is zero, and humd still sends it the blooms on flowers it
   alone keeps.
5. A cancel crosses. A cancelled bloom wilts with `reason: "cancel"`
   whether it was waiting or being grown, and the words its cell then
   brings break that cell's bloom off with `code: "nothing-to-grow"`.
6. A cell that opens empty is waiting. The first time it waits for a
   bloom; one with a bloom in it is shown that bloom again, which is
   how a cell that lost its place finds it.
7. A cell leaves by cancelling its bloom. The bloom that was in it goes
   back to the front and crosses with the next cell.

## Which bloom is a cell

humd writes on every tone the bee that sounded it, the envelope's `bid`.
The keeper reads the entry of the bee that opened a bloom, and a bloom
from a bee entered under `beekeeper` is a cell. Every other bloom waits,
whoever opened it: a bee entered under another hive, a bee entered on
another machine, a tone that came bare of its `bid`.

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

This first keeper carries words, and words alone. A bloom that opened
empty breaks off: `empty-prompt`, or `cannot-grow-on` when it meant to
grow on from its graft. Tools stay with the bloom: its tendrils are
beyond a cell's reach. How the bloom asked to be grown (`temperature`,
`season`, `frost` and the rest) is dropped.

## A terminal as a cell

```sh
beekeeper cell             # the first flower
beekeeper cell adil --as desk
```

It opens an empty bloom and waits. Each bloom that reaches the
flower is printed with the hive and bee that opened it; the line typed
under it is what that bloom grows, and the terminal waits for the next.
Its sid is `beekeeper-<label>-<flower>`, so a terminal started again
takes up the bloom that was in it.

## Settings

| setting | what it is |
|---|---|
| `HUM_BEEKEEPER_FLOWERS` | the flowers to keep, comma separated |
| `flowers` in `$XDG_CONFIG_HOME/hum/hives/beekeeper.json` | the same, as a list; the variable wins |

By default the keeper keeps one flower, named after whoever runs it.

```sh
HUM_BEEKEEPER_FLOWERS=adil hum hive hives/beekeeper install
```

## Propensity

| statefulness | richness | wire shape | hides |
|---|---|---|---|
| stateless | lean | `beekeeper` | tools, sampling, everything but words |

The nurse is hosted by [`hum-nest`](../../hum-nest), and speaks what
every nurse it hosts does.

## Where it stops today

- A cell comes from a bee entered on the keeper's own machine. A bee on
  a peer humd is entered there, so its blooms wait.
- A bloom whose forager disconnected still waits, and what its cell
  brings is dropped.
- A bloom waits as long as it takes. A forager with little patience
  cancels first, and that call is the forager's.
- A cell whose bee disconnected and left its bloom open is still fed
  the next bloom, which waits on it.
- Blooms and cells are kept in memory: the keeper starting again, or
  humd going away, loses the ones open.

## Tests

```sh
cargo test
```

`src/keeper.rs` holds the keeper, which says which bloom is a cell and
carries a cell's blooms to and from the nest, with its tests. The line
of waiting blooms, the cross and the headroom are the nest's, tested in
`hum-nest/src/cells.rs`.
`tests/cross.rs` runs a humd, the keeper as its own process, a bee of
another hive opening blooms, and a bee of this hive as its cell.
