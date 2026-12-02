#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

if [ ! -x ./result/bin/fleet-sim ]; then
  echo "result/bin/fleet-sim is missing or stale; running nix build..." >&2
  nix build
fi

tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT

cat > "$tmp" <<'EOF'
{"command":"init","parameters":{"travel_times":[[0,4,7],[4,0,3],[7,3,0]],"dock_throughput":[2,4,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":2}]}}
{"command":"set_destination","parameters":{"vessel_id":"v1","destination":1}}
{"command":"tick","parameters":{}}
{"command":"get_state","parameters":{}}
EOF

./result/bin/fleet-sim < "$tmp"
