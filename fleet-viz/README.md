# fleet-viz

A Ratatui terminal renderer for the Fleet Simulation Engine.

`fleet-viz` reads the same newline-delimited JSON transcript as `fleet-sim` and
renders the world after `init` and every successful `tick`.

## Usage

From the workspace root:

```sh
cargo run -p fleet-viz -- fleet-sim/tests/transcripts/stress.ndjson --step
```

Or against the Nix-built binary:

```sh
./result/bin/fleet-viz fleet-sim/tests/transcripts/stress.ndjson --step
```

## Modes

- `--step` — render one tick per Enter key press.
- `--all` — render every tick automatically. This is the default.
- `--repeat` — render every tick, then repeat with the configured delay between
  full runs.

Use `--delay-ms N` to control the automatic frame delay. The default is 500 ms.
Press `q` or `Esc` to quit.

If no transcript path is given, commands are read from stdin.
