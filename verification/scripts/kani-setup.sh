#!/usr/bin/env bash
# Installs Kani under $KANI_HOME (inside .nix-deps/). Run inside `nix develop .#kani`.
# The release bundle and the Rust toolchain come from the nix store; only the
# `cargo kani` front end is built from crates.io.
set -euo pipefail

: "${KANI_HOME:?run inside nix develop .#kani}"

if [ -z "${KANI_BUNDLE}" ]; then
  echo "No Kani release bundle is pinned for this platform." >&2
  exit 1
fi

if [ ! -x "$KANI_HOME/cargo/bin/cargo-kani" ]; then
  cargo install --locked kani-verifier --version "$KANI_VERSION" --root "$KANI_HOME/cargo"
fi

if [ ! -e "$KANI_HOME/kani-$KANI_VERSION/toolchain" ]; then
  cargo kani setup --use-local-bundle "$KANI_BUNDLE" --use-local-toolchain "$KANI_TOOLCHAIN"
fi
