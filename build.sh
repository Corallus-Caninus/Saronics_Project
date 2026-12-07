#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

echo "==> nix build"
nix build

echo "==> nix flake check"
nix flake check

echo "==> cargo test"
nix develop -c cargo test --workspace
