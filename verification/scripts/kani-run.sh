#!/usr/bin/env bash
# Runs every Kani harness in money-kani, sequentially, each under its own time
# limit (seconds, default 600). Run inside `nix develop .#kani` after kani-setup.sh.
# Extra arguments are passed to `cargo kani` (e.g. `--harness p2`).
set -euo pipefail

limit="${1:-600}"
shift || true
cd "$(dirname "$0")/../money-kani"

cargo kani -Z unstable-options --harness-timeout "${limit}s" --output-format terse "$@"
