#!/usr/bin/env bash
# Builds the Lean project, which checks every proof. Run inside
# `nix develop .#aeneas`. elan installs the Lean version from lean-toolchain
# into $ELAN_HOME (under .nix-deps/); the Mathlib build cache is downloaded
# instead of compiling Mathlib.
set -euo pipefail

cd "$(dirname "$0")/../money-aeneas/lean"
if [ ! -d .lake/packages/mathlib/.lake/build ]; then
  lake update
  lake exe cache get
fi
lake build
