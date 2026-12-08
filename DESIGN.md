# Fleet Simulation Engine — Design Document
## 1. Overview
The Fleet Simulation Engine is a deterministic, command-driven simulator for a
fleet of vessels. It reads newline-delimited JSON commands from stdin, processes
them in order, and writes exactly one JSON response per command to stdout.
The design covers three layers of the specification:
- the base vessel simulation,
- cargo and dock operations,
- historical queries over committed state.
The simulator is single-threaded and self-contained. Its observable state is the
current world, the committed history, and the JSON responses emitted to stdout.
## 2. Goals and Constraints
The primary design goals are:
- deterministic behavior for a given command sequence,
- a complete and predictable JSON protocol,
- explicit separation between committed and planned state,
- atomic tick boundaries,
- validation before state commitment,
- reproducible builds and testing.
The implementation uses a single-process command loop because it directly
satisfies ordered command processing and deterministic tick semantics. History
persistence is the only optional stateful side effect, and it is selected
through configuration.
Rust is used for its type system and exhaustive handling of command and phase
variants. Nix provides reproducible builds and a consistent development
environment. The Nix flake builds the workspace reproducibly. The history backend is
selected at runtime through a `dyn HistoryStore` trait object.
## 3. Architecture
The runtime flow is:
```text
stdin -> runner -> Engine -> Command -> Simulation / HistoryStore -> Response -> stdout
```
The code is divided by responsibility:
- **`main`** loads configuration, constructs the history backend, creates the
  engine, and connects stdin/stdout to the runner.
- **`runner`** owns the newline-delimited JSON loop. It reads one command,
  delegates it to the engine, writes one response, and flushes the output.
- **`protocol`** defines the JSON request and response envelope, the command
  parameter types, and the typed `Command` enum. It converts raw JSON into
  typed commands and reports malformed input and unknown commands.
- **`engine`** owns the optional active simulation. It enforces initialization
  ordering, dispatches typed commands, records history after initialization and
  ticks, and answers historical queries.
- **`simulation`** contains the actual state machine: the travel network,
  throughput ledger, cargo movement operations, committed world, planned world,
  command semantics, and tick preview/commit behavior.
- **`model`** defines the domain types: vessel and location identifiers, ticks,
  positive quantities, vessel phases, cargo inventories, vessels, `World`
  snapshots, and JSON response views.
- **`history`** defines the `HistoryStore` interface and its memory, disk, and
  SQLite implementations.
- **`config`** parses TOML and selects the configured history backend.
- **`error`** defines typed failures and their user-facing messages.
The architecture deliberately keeps protocol parsing, session control,
simulation transitions, and persistence separate. This allows the simulation to
be tested through the same `Engine` interface used by the binary while the
runner can also be tested with in-memory streams.
## 4. Domain Model
The central domain types are:
- `VesselId`: a strongly typed vessel identifier.
- `Location`: a non-negative location index.
- `Tick`: the simulation time step.
- `Quantity`: a positive cargo quantity.
- `Phase`: the vessel's idle, transit, or docked state.
- `CargoItem`: a destination and quantity.
- `CargoInventory`: the cargo held by a vessel or dock.
- `Vessel`: a phase and a cargo inventory.
- `World`: a complete point-in-time snapshot of the simulation, containing the
  tick, all vessels, and all dock inventories.
`CargoInventory` preserves insertion order, merges entries that share a
destination, and supports quantity lookup, addition, and taking one unit. This
keeps cargo behavior in one place and makes dock and vessel inventory handling
identical. Vessels and docks are stored in ordered maps, so output is
deterministic.
The world has two views:
- **Committed state** is the state confirmed by the last tick.
- **Planned state** is the state produced by commands since that tick.
Commands validate against committed state where the specification requires it,
but they update planned state. `get_state` returns planned state. Historical
queries return committed snapshots.
## 5. Tick and State Transitions
A tick is the atomic clock edge of the simulation. Commands accumulate in
planned state between ticks. At each tick the simulator:
1. advances the tick counter by exactly one,
2. resolves vessels whose arrival tick has been reached,
3. applies the optional cargo manifest to the new state,
4. records the new committed state in history,
5. commits planned state, and
6. resets per-tick throughput usage.
A vessel that arrives at tick T reports idle at tick T, not transit. It may be
commanded again in that same tick. No intra-tick state is externally
observable; history contains only committed tick boundaries.
The vessel phase transitions are:
```text
idle -> transit -> idle
idle -> docked -> idle
```
`set_destination` starts transit from a committed idle vessel. `dock` changes a
committed idle vessel to docked. `undock` changes a committed docked vessel back
to idle. All three update planned state and are committed by the next tick.
## 6. Command Protocol
Every command produces one JSON response:
```json
{"status":"ok","payload":{...}}
{"status":"error","payload":{"message":"..."}}
```
Commands are parsed into a typed `Command` enum before reaching the simulation.
This keeps raw JSON values out of the state machine and makes command handling
explicit.
### `init`
`init` must be the first command and may only be called once. It returns the
world state at tick 0.
Required parameters:
- `travel_times`: an N x N integer matrix. Diagonal entries are zero and every
  off-diagonal entry is positive.
- `dock_throughput`: an N-entry array of positive integers.
- `vessels`: a list of unique vessel IDs and valid locations. Each vessel starts
  idle.
- `cargo_manifest`: optional entries of location, destination, and positive
  quantity. Invalid entries reject the entire command. Duplicate
  location/destination entries merge.
After validation, the engine stores the initial world as both committed and
planned state and records the tick-0 history snapshot.
### `tick`
`tick` advances the simulation by one time step. Its optional `cargo_manifest`
adds cargo to the newly committed dock inventories. Manifest validation is
atomic: an invalid manifest rejects the tick without advancing time or changing
state.
### `set_destination`
Valid only when committed state is idle. The destination must differ from the
vessel's current committed location. The arrival tick is:
```text
committed_tick + travel_times[from][destination]
```
The command updates planned state to transit. Multiple `set_destination`
commands before the next tick override one another.
### `dock` and `undock`
`dock` is valid when committed state is idle and sets planned state to docked at
the current location. `undock` is valid when committed state is docked and sets
planned state to idle at the current location.
Both commands affect planned state and are committed by the next tick. Repeated
`dock` while committed idle and repeated `undock` while committed docked are
accepted. Dock cargo operations require the vessel to remain docked in planned
state, so `load`, `unload`, and `swap` after an `undock` are rejected.
### `load`, `unload`, and `swap`
These operations require a committed docked vessel and a dock location.
- `load` moves one cargo unit from dock to vessel.
- `unload` moves one cargo unit from vessel to dock.
- If an unloaded cargo's destination equals the vessel's current location, the
  cargo is delivered and removed from the simulation instead of being added to
  the dock.
- `swap` performs one load and one unload atomically and counts as one dock
  operation.
Cargo operations are transactional. The simulator validates all required
inventory moves and throughput availability before applying them to a cloned
planned state. A failed operation therefore leaves planned state unchanged.
### `get_state` and `get_state_at`
`get_state` returns planned state. `get_state_at` returns the committed snapshot
recorded at a requested tick. Negative ticks and ticks beyond the current
committed tick are rejected. Historical queries never expose intra-tick state.
## 7. Dock Throughput
Each dock has an independent per-tick limit. `dock_throughput[location]` is the
maximum number of cargo operations across all vessels at that dock between
ticks.
- Each successful `load`, `unload`, or `swap` consumes one operation.
- `swap` consumes one operation even though it performs two cargo transfers.
- Failed operations consume nothing.
- Operations from all vessels at the same dock share the limit.
- Throughput usage resets when a tick commits.
The throughput ledger is separate from world state because it represents
per-tick accounting rather than durable simulation state.
## 8. History and Configuration
History stores committed world snapshots. The initial tick-0 state is recorded
during `init`, and each successful `tick` records the new committed state.
`HistoryStore` exposes reset, record, and lookup operations. The available
backends are:
- **memory**: the default; snapshots are held in memory.
- **disk**: one JSON snapshot per tick in a configured directory.
- **SQLite**: snapshots in a `history(tick, state)` table.
Configuration is loaded from `fleet-sim.toml` or `FLEET_SIM_CONFIG`:
```toml
[history]
backend = "memory" # memory | disk | sqlite
path = "history"
```
Relative paths resolve against the configuration file's directory. The backend
is selected once at startup and passed to the engine as a trait object.
## 9. Validation and Error Handling
Input is validated before it can affect committed state:
- `fleet-sim/src/protocol.rs` — malformed JSON, missing or invalid parameters, and
  unknown commands.
- `fleet-sim/src/engine.rs` — commands before `init`, a second `init`, and invalid
  historical ticks.
- `fleet-sim/src/simulation.rs` — unknown vessels, invalid or out-of-range locations,
  invalid travel matrices, missing or non-positive throughput values, invalid
  cargo manifests, missing cargo inventory, insufficient dock throughput, and
  tick/operation overflow.
- `fleet-sim/src/model.rs` — cargo quantity overflow and missing-cargo inventory errors.
- `fleet-sim/src/history.rs` — unavailable historical state and persistence failures.
- `fleet-sim/src/config.rs` — invalid configuration and missing history paths.
User-facing messages are defined in `fleet-sim/src/error.rs`.
The protocol distinguishes success and failure through the `status` field.
Failures include a message in `payload.message`.
Validation and transactional application preserve the invariant that a failed
command does not leave a partially updated planned or committed state. History
recording for a tick occurs before the new state is committed, so a history
failure also leaves the simulation unchanged.
## 10. Tests and Verification
The implementation is verified at several levels:
- `fleet-sim/tests/engine.rs` — 14 command-level tests exercise initialization, ticks,
  destinations, docking, cargo, throughput, errors, and history through
  `Engine::handle_line`.
- `fleet-sim/tests/history.rs` — 10 tests exercise all history backends, TOML parsing,
  path handling, and the generic runner.
- `fleet-sim/tests/spec_cases.rs` — 10 specification tests cover the PDF scenarios and
  edge cases, including shared, cumulative, per-dock, and resetting throughput
  limits.
- `fleet-sim/tests/transcripts/` and `scripts/check-transcripts.sh` — black-box
  input/output tests feed representative command files to the built binary and
  compare every response line with expected JSON output. The cases cover the
  base simulation, cargo operations, errors, historical queries, and a
  six-vessel stress scenario.
- `flake.nix`, invoked through `build.sh` — Nix checks verify the package
  build, the Rust test suite, the black-box input/output tests, the dev shell,
  and the formatter.
The Rust suite contains 35 tests: 15 in `fleet-sim/tests/engine.rs`, 10 in
`fleet-sim/tests/history.rs`, and 10 in `fleet-sim/tests/spec_cases.rs`. The black-box input/output
cases are additional binary-level checks and are not included in the 35-test
count.
## 11. Tradeoffs
The committed/planned split adds state duplication, but it directly models the
specification's distinction between commands that update planned state and ticks
that commit it. Planning without that split would make validation and history
semantics harder to express.
Cargo inventories use insertion-ordered storage instead of destination-sorted
storage. This preserves the existing response order and makes manifest additions
stable. The tradeoff is linear lookup by destination, which is acceptable for the
small state sizes in this simulation.
History is abstracted behind a trait so the simulator is independent of storage.
Memory is the default for simplicity; disk and SQLite provide optional durable
snapshots.
Command processing is synchronous and ordered, which preserves the protocol's
execution-order semantics.
