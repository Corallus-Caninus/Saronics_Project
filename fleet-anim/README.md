# fleet-anim

A Ratatui ASCII river animation driven by the same NDJSON transcripts used by
`fleet-sim` and `fleet-viz`.

The animation displays:

- dock inventories,
- multiple vessel IDs,
- vessels moving between locations,
- vessel cargo,
- a red outer border on ticks where an error command was bypassed.

Run directly:

```sh
./result/bin/fleet-anim demo/ndjson/short.ndjson --once
```

Use the demos:

```sh
./demo/fleet-anim/short.sh
./demo/fleet-anim/medium.sh
./demo/fleet-anim/long.sh
```

Options:

```sh
--once
--loop
--delay-ms N
--steps N
```

`--steps` controls interpolation frames per simulation tick. Press `q` or `Esc`
to quit.
