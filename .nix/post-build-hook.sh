#!/bin/sh
set -eu
cache=/home/bada/Code/Career/Saronics_Project/.nix-cache
mkdir -p "$cache"
# OUT_PATHS is provided by the Nix daemon and is intentionally word-split.
exec /run/current-system/sw/bin/nix copy --to "file://$cache" $OUT_PATHS
