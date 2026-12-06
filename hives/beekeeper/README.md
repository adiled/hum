---
title: "beekeeper"
description: "a nurse that grows nothing itself: it keeps flowers, and each is grown by whoever visits it"
---

# beekeeper

> _a nurse that grows nothing itself: it keeps flowers, and each is grown by whoever visits it_

A nurse with no cells. It keeps **flowers**: a flower is a model the
keeper claims by name, and any forager can open a bloom on it. What
grows that bloom is a **visit**: another bloom, opened on the same flower
by a bee entered under the beekeeper's own hive.

## A flower, and a visit

A bloom opened on a flower stays open and waits. A visit leaves carrying
the oldest bloom waiting there: the visit's own bloom grows the words the
waiting one opened with, and wilts. The next bloom opened on the visit's
sid brings what the carried bloom grows: its words unfurl there, and the
carried bloom wilts. That same bloom then waits to carry the one after.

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

1. It adds nothing. The words a visit carries are the words the bloom
   opened with, and the words a bloom grows are the words a visit
   brought.
2. First opened, first visited. Blooms wait in the order they opened,
   visits in the order they came, and the oldest of each meet.
3. A visit brings what the bloom it carried grows, and no other. Two
   visits carrying two blooms each answer their own.
4. A flower has room while a visit waits on it. The keeper claims as
   `headroom` the visits waiting with nothing to carry, so humd sends a
   bloom to a flower something is tending before one nothing is.
5. A cancel crosses. A cancelled bloom wilts with `reason: "cancel"`
   whether it was waiting or carried, and the words a visit then brings
   for it break that visit off with `code: "nothing-carried"`.
6. A visit with no words carries nothing in. The first one only waits;
   one that was carrying a bloom sets it down at the front and takes it
   up again, which is how a visit that lost its place finds it.

## Which bloom is a visit

humd writes on every tone the bee that sounded it, the envelope's `bid`.
The keeper reads the entry of the bee that opened a bloom, and a bee
entered under `beekeeper` is a visit. Every other bloom waits: one with
no `bid`, one from a bee entered under another hive, one from a bee with
no entry on the keeper's machine.

A bee visits by being entered under this hive as a forager:

```sh
hum bee enter --hive beekeeper --role forager --as mouth
```

and then opening blooms on the flower as any forager does.

## What a visit carries

The visit's bloom grows one text petal: the waiting bloom's text petals,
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
from its graft. Tools do not cross: a visit cannot reach a tendril of
the bloom it carries. How the bloom asked to be grown (`temperature`,
`season`, `frost` and the rest) is dropped, since a visit grows as it
grows.

## From a terminal

The hive's own way to visit is a terminal:

```sh
beekeeper visit            # the first flower
beekeeper visit adil --as desk
```

It opens a bloom with no words and waits. Each bloom that reaches the
flower is printed with the hive and bee that opened it; the line typed
under it is what that bloom grows, and the terminal waits for the next.
Its sid is `beekeeper-<label>-<flower>`, so a terminal started again
takes up the bloom it was carrying.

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

- A visit comes from a bee entered on the keeper's own machine. A bee
  on a peer humd has no entry here, so its blooms wait.
- A bloom whose forager disconnected still waits, and what a visit
  brings for it reaches no one.
- A bloom waits as long as it takes. A forager with little patience
  cancels first, and the keeper has no say in that.
- Blooms and visits are kept in memory: the keeper starting again, or
  humd going away, loses the ones open.

## Tests

```sh
cargo test
```

`src/keeper.rs` holds the keeper whole, with no thrum, and its tests.
`tests/visit.rs` runs a humd, the keeper as its own process, a bee of
another hive opening blooms, and a bee of this hive visiting.
