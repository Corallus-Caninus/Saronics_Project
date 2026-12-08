#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
anim="$root/fleet-anim/run.sh"

if [ ! -x "$anim" ]; then
  echo "fleet-anim launcher not found: $anim" >&2
  exit 1
fi

if [ "$#" -eq 0 ]; then
  set -- --once --steps 24 --delay 0.05
fi

exec "$anim" "$@"
