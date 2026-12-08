# hum-nest

> _a nurse's nest, as a library_

A nest is the cells a hive hosts and the blooms waiting for one. This
crate is that, for a Rust nurse, in parts that can be used apart.

| part | what it is |
|---|---|
| the contract (`Nurse`, `Egg`, `Cell`) | what a hive writes: how it raises a cell, and what a cell is |
| `Nest` (`hum_nest::nest`) | the cells and the waiting blooms. Give it tones with `opens`, `cancel` and `feeds`, let a cell be in it with `be`, and it sounds what grows through the function it was made with |
| `NestConfig` (`hum_nest::config`) | the `nest` section of a hive's config: its room, and its bounds |
| `hum_nest::process` | what belongs to a cell that is a process: `Bounds`, `tend`, `Vitals` |
| `serve_nurse` (`hum_nest::serve`) | a `Nest` run on a thrum link to humd |
| `hum_nest::suspicion` | classifiers humd's drone reads a cell's words with |

## A cell

A cell is empty or has a bloom in it. It says its `model`, and whether
it is `open`:

- kept for one sid (`open: false`): that sid's blooms alone grow in it,
  one after another, and a cancel is fed to it to stop the bloom
  growing there;
- open: any bloom of its model grows in it, one at a time, and it is
  empty again when that bloom closes. A cancel closes the bloom and
  leaves the cell.

A nest asks its nurse to `raise` a cell for a bloom still waiting for
one, and a cell may also come to it of its own accord, with `Nest::be`.
A bloom whose cell is still to come waits, first opened first grown.

A cell reaches its bloom's tools by saying `tendril-reach`, and the nest
feeds it the `tendril-result`, as it does every tone of the bloom.

## Room, and bounds

The nest has room for `maxCells` cells kept for a sid, and its
`headroom` is its empty cells and the cells it may still raise. A cell it
lets go, to make room or past its bounds, is stilled, and speaks for the
bloom in it until it leaves.

Everything that speaks of a machine is apart from that: `idleMs`,
`wallClockMs` and the process bounds, in `hum_nest::process` and the
nest's `bounded` part. An open cell is outside them.

## Running one by hand

```rust
let nest = Nest::new(nurse, NestConfig::default(), Ground::default(), |tone| send(tone));
nest.opens(prompt).await?;
nest.cancel(cancel).await;
```

`serve_nurse` does this over a thrum link, and offers each tone to
`Nurse::hears` first.

## Tests

```sh
cargo test -p hum-nest
```
