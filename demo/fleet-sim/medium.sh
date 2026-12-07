#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
binary="$root/result/bin/fleet-sim"
input="$root/demo/ndjson/medium.ndjson"

if [ ! -x "$binary" ]; then
  echo "fleet-sim is not built; running nix build..." >&2
  (cd "$root" && nix build)
fi

exec "$binary" < "$input"
