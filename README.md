# Fleet Simulation Engine

Discrete-time vessel/cargo simulation driven by newline-delimited JSON on
stdin, with one JSON response per command on stdout.

## Build

```sh
nix build
./result/bin/fleet-sim
nix run .#default
```

The Nix build uses `cargo-dyndrv` and requires Nix >= 2.36 with
`ca-derivations`, `dynamic-derivations`, and `builder-rpc-v0`.

## Test

```sh
nix develop -c cargo test
nix develop -c cargo clippy -- -D warnings
nix develop -c cargo fmt --check
```

## Run

```sh
./result/bin/fleet-sim < commands.ndjson
```

Example input:

```json
{"command":"init","parameters":{"travel_times":[[0,4,7],[4,0,3],[7,3,0]],"dock_throughput":[2,4,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":2}]}}
{"command":"set_destination","parameters":{"vessel_id":"v1","destination":1}}
{"command":"tick","parameters":{}}
{"command":"get_state","parameters":{}}
```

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

## Persistence

The project and a local Nix binary cache are stored on a persistent ext4
filesystem in USB partition 3. They are auto-mounted at boot using
`systemd.mount-extra`; see `PERSISTENCE.md` for the cache and fallback details.

## Golden transcripts

The golden transcripts exercise the Nix-built binary end to end:

```sh
nix flake check
# or against a locally built binary:
./scripts/check-transcripts.sh ./result/bin/fleet-sim
```
