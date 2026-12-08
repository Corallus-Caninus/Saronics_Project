#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
binary="$root/result/bin/fleet-anim"
input="$root/demo/ndjson/medium.ndjson"

if [ ! -x "$binary" ]; then
  echo "fleet-anim is not built; running nix build..." >&2
  (cd "$root" && nix build)
fi

if [ "$#" -eq 0 ]; then
  set -- --once --delay-ms 100 --steps 3
fi

exec "$binary" "$input" "$@"
