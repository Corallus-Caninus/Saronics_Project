# fleet-anim

A small ASCII animation of a boat moving between three docks.

The boat loads one cargo item at each dock, sails to the next dock, unloads the
previous item, and picks up the local cargo. The animation then returns to Dock 0
and repeats.

Run:

```sh
./run.sh
```

Options:

```sh
./run.sh --once
./run.sh --delay 0.15
./run.sh --steps 20
./run.sh --no-clear
```

Press `Ctrl-C` to stop an endless run. Python 3 is the only dependency.
