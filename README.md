# Fleet Simulation Engine

Discrete-time vessel/cargo simulation driven by newline-delimited JSON on
stdin, with one JSON response per command on stdout.

The repository is a Cargo workspace:

- `fleet-sim/` — the simulation library and `fleet-sim` binary.
- `fleet-viz/` — an optional Ratatui terminal renderer.

## Usage

Run these from the project root. The project is normally already mounted here
on the live system.

### Build and verify

```sh
./build.sh
```

This runs:

```sh
nix build
nix flake check
nix develop -c cargo test --workspace
```

The flake builds the workspace and runs the Rust tests and black-box transcript
checks.

### Run the demo

```sh
./demo.sh
```

The demo writes this command file and pipes it through the built binary:

```json
{"command":"init","parameters":{"travel_times":[[0,4,7],[4,0,3],[7,3,0]],"dock_throughput":[2,4,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":2}]}}
{"command":"set_destination","parameters":{"vessel_id":"v1","destination":1}}
{"command":"tick","parameters":{}}
{"command":"get_state","parameters":{}}
```

Equivalently:

```sh
cat > /tmp/demo.ndjson <<'EOF'
{"command":"init","parameters":{"travel_times":[[0,4,7],[4,0,3],[7,3,0]],"dock_throughput":[2,4,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":2}]}}
{"command":"set_destination","parameters":{"vessel_id":"v1","destination":1}}
{"command":"tick","parameters":{}}
{"command":"get_state","parameters":{}}
EOF

./result/bin/fleet-sim < /tmp/demo.ndjson
```

Each input line produces exactly one JSON output line.

### Interactive use

```sh
./result/bin/fleet-sim
```

Paste one JSON command per line, press Enter after each, and press `Ctrl-D`
when finished.

### Other useful commands

```sh
nix run .#default < /tmp/demo.ndjson
./scripts/check-transcripts.sh ./result/bin/fleet-sim
git status
git log --oneline --graph --decorate
```

`result/bin/fleet-sim` is a build output. If it is stale or missing after a
reboot, run `nix build` (or `./build.sh`) to recreate it.

### Visualize the simulation

`fleet-viz` renders the world with Ratatui. It reads the same NDJSON transcript
and renders the state after `init` and every successful `tick`.

```sh
# Step one tick per Enter key
./result/bin/fleet-viz fleet-sim/tests/transcripts/stress.ndjson --step

# Play every tick automatically
./result/bin/fleet-viz fleet-sim/tests/transcripts/stress.ndjson --all --delay-ms 250

# Play every tick, then repeat with the delay between full runs
./result/bin/fleet-viz fleet-sim/tests/transcripts/stress.ndjson --repeat --delay-ms 500
```

Press `q` or `Esc` to quit. Use `cargo run -p fleet-viz -- ...` if you do not
want to build through Nix first.

## Demos

The `demo/` directory contains short, medium, and long NDJSON scenarios for
both tools. See `demo/README.md` for details.

```sh
./demo/fleet-sim/short.sh
./demo/fleet-sim/medium.sh
./demo/fleet-sim/long.sh

./demo/fleet-viz/short.sh
./demo/fleet-viz/medium.sh
./demo/fleet-viz/long.sh
```

## History storage

History is backed by a `HistoryStore` implementation selected in
`fleet-sim.toml`. Ready-to-run configurations are checked in for each backend:

```sh
FLEET_SIM_CONFIG="$PWD/history-memory.toml" ./demo/fleet-sim/short.sh
FLEET_SIM_CONFIG="$PWD/history-disk.toml" ./demo/fleet-sim/short.sh
FLEET_SIM_CONFIG="$PWD/history-sqlite.toml" ./demo/fleet-sim/short.sh
```

The corresponding configuration files are:

```toml
# history-memory.toml
[history]
backend = "memory"
```

```toml
# history-disk.toml
[history]
backend = "disk"
path = "history"
```

```toml
# history-sqlite.toml
[history]
backend = "sqlite"
path = "history.sqlite"
```

- `memory` is the default and stores snapshots in RAM.
- `disk` stores one JSON snapshot per tick under `path`.
- `sqlite` stores snapshots in a `history(tick, state)` table in `path`.

Set `FLEET_SIM_CONFIG=/path/to/config.toml` to use a different config file.
Relative paths are resolved relative to the config file. Disk and sqlite
artifacts are git-ignored by default.

## Behaviour notes

- Commands are validated against committed state and applied to planned state.
- `tick` advances exactly one tick, commits planned state, resolves arrivals,
  applies optional `cargo_manifest`, and resets per-tick dock operation counts.
- `set_destination` to the vessel's current location is rejected.
- Dock operations require the vessel to be docked in both committed and planned
  state; `undock` cancels later dock operations in the same tick.
- `dock`/`undock` are idempotent when the planned state already matches.
- Each successful `load`, `unload`, or `swap` counts as one dock operation.
  Failed commands do not consume throughput.
- Unloading cargo whose destination equals the vessel's current location
  delivers it (removes it from the simulation).
- `get_state` returns planned state; `get_state_at(T)` returns committed
  historical state for `0 <= T <= current tick`.
- Cargo arrays preserve the order in which destinations were first added.

## Black-box input/output tests

The black-box tests exercise the Nix-built binary through stdin/stdout. The
stress fixture covers six vessels across four locations, throughput contention,
cargo and dock operations, history queries, and error recovery:

```sh
./result/bin/fleet-sim < fleet-sim/tests/transcripts/stress.ndjson
```

Run the full suite:

```sh
nix flake check
# or against a locally built binary:
./scripts/check-transcripts.sh ./result/bin/fleet-sim
```

## Persistence

The project and a local Nix binary cache are stored on a persistent ext4
filesystem on the USB drive. They are auto-mounted at boot using
`systemd.mount-extra`; see `PERSISTENCE.md` for the cache and fallback details.
