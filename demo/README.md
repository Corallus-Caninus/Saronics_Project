# Demos

Three deterministic transcript sizes are shared by the simulator and visualizer:

| Example | Input | Commands | Purpose |
|---|---|---:|---|
| Short | `ndjson/short.ndjson` | 15 | Two vessels, one cargo operation, a few ticks. |
| Medium | `ndjson/medium.ndjson` | 37 | Four vessels across four locations, dock contention, cargo delivery, history queries, and an intentional future-tick error. |
| Long | `ndjson/long.ndjson` | 82 | Six vessels, throughput contention, swap/delivery behavior, history, and intentional errors. |

## Fleet simulator

Run the text interface on each transcript:

```sh
./demo/fleet-sim/short.sh
./demo/fleet-sim/medium.sh
./demo/fleet-sim/long.sh
```

Each script pipes the matching NDJSON file into `result/bin/fleet-sim` and
prints one JSON response per command. If the binary is missing, the script runs
`nix build` first.

## Fleet animation

The Rust ASCII animation uses the same transcripts as the simulator and
visualizer:

```sh
./demo/fleet-anim/short.sh
./demo/fleet-anim/medium.sh
./demo/fleet-anim/long.sh
```

Each script runs the matching `demo/ndjson/<name>.ndjson` file through
`fleet-anim`. Error commands are bypassed; the animation flashes a red outer
border on the affected tick. Pass options through to the renderer:

```sh
./demo/fleet-anim/short.sh --delay-ms 50 --steps 1
```

## Fleet visualizer

Run the terminal renderer on each transcript:

```sh
./demo/fleet-viz/short.sh
./demo/fleet-viz/medium.sh
./demo/fleet-viz/long.sh
```

The renderer shows each location as an indexed grid cell with its dock cargo and
present vessels. The Movement panel shows vessels in transit. The default is
automatic playback with a delay between ticks. Any arguments are passed through
to `fleet-viz`, so the same examples can be used for stepping or repeating:

```sh
./demo/fleet-viz/medium.sh --step
./demo/fleet-viz/long.sh --repeat --delay-ms 200
```

Press `q` or `Esc` to quit.
