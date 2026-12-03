#!/bin/sh
set -eu
cache=/home/JWard/Code/Career/Saronics_Project/.nix-cache
store=/nix/.rw-store/store
export PATH=/run/current-system/sw/bin:$PATH

[ -d "$store" ] || exit 0
mkdir -p "$cache"

tmp=$(mktemp)
find "$store" -mindepth 1 -maxdepth 1 -printf '%f\n' \
  | grep -E '^[0-9a-z]{32}-' \
  | grep -v '\.drv$' \
  | sed 's|^|/nix/store/|' > "$tmp"

if [ -s "$tmp" ]; then
  if ! xargs -r nix copy --to "file://$cache" < "$tmp"; then
    echo "warning: failed to copy some writeable Nix store paths to the USB cache" >&2
  fi
fi
rm -f "$tmp"
