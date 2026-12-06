# hum-nest

> _a nurse's nest, as a library_

A nest is the cells a hive hosts and the blooms waiting for one. This
crate is that, for a Rust nurse, in parts that can be used apart.

| part | what it is |
|---|---|
| the contract (`Nurse`, `Egg`, `Cell`) | what a hive writes: how it raises a cell, and what a cell is |
| `Nest` (`hum_nest::nest`) | the cells and the waiting blooms. Give it tones with `opens`, `cancel` and `feeds`, give it cells with `take`, and it sounds what grows through the function it was made with |
| `NestConfig` (`hum_nest::config`) | the `nest` section of a hive's config: its room, and its bounds |
| `hum_nest::process` | what belongs to a cell that is a process: `Bounds`, `tend`, `Vitals` |
| `hum_nest::mcp` | the MCP a cell reaches its bloom's tools through |
| `serve_nurse` (`hum_nest::serve`) | a `Nest` run on a thrum link to humd, with its MCP |
| `hum_nest::suspicion` | classifiers humd's drone reads a cell's words with |

## A cell

A cell is empty or has a bloom in it. It says its `model`, and whether
it is `open`:

- kept for one sid (`open: false`): that sid's blooms alone grow in it,
  one after another, and a cancel stills it;
- open: any bloom of its model grows in it, one at a time, and it is
  empty again when that bloom closes. A cancel closes the bloom and
  leaves the cell.

A nest gets a cell by asking its nurse to `raise` one for a bloom that
has none, or by being handed one with `Nest::take`. A bloom with no cell
waits, first opened first grown.

## Room, and bounds

The nest has room for `maxCells` cells kept for a sid, and its
`headroom` is its empty cells and the cells it may still raise.

Everything that speaks of a machine is apart from that: `idleMs`,
`wallClockMs` and the process bounds, in `hum_nest::process` and the
nest's `bounded` part. An open cell is outside them.

## Running one without `serve_nurse`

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
