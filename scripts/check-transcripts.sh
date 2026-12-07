#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  echo "usage: $0 <fleet-sim> [transcript-dir]" >&2
  exit 2
fi

bin=$1
dir=${2:-$(cd "$(dirname "$0")/.." && pwd)/fleet-sim/tests/transcripts}

[ -x "$bin" ] || { echo "not executable: $bin" >&2; exit 1; }
[ -d "$dir" ] || { echo "transcript dir not found: $dir" >&2; exit 1; }

shopt -s nullglob
inputs=("$dir"/*.ndjson)
if [ "${#inputs[@]}" -eq 0 ]; then
  echo "no transcripts found in $dir" >&2
  exit 1
fi

tmpdir=$(mktemp -d)
trap 'rm -rf "$tmpdir"' EXIT

fail=0
for input in "${inputs[@]}"; do
  case "$input" in
    *.expected.ndjson) continue ;;
  esac

  expected="${input%.ndjson}.expected.ndjson"
  if [ ! -f "$expected" ]; then
    echo "missing expected output: $expected" >&2
    fail=1
    continue
  fi

  name=$(basename "${input%.ndjson}")
  actual="$tmpdir/$name.actual.ndjson"

  if ! "$bin" < "$input" > "$actual"; then
    echo "binary failed on $input" >&2
    fail=1
    continue
  fi

  if diff -u --label "$expected" --label "$actual" "$expected" "$actual"; then
    echo "ok: $name"
  else
    fail=1
  fi
done

exit "$fail"
