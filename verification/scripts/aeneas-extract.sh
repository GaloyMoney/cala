#!/usr/bin/env bash
# Regenerates verification/money-aeneas/lean/MoneyAeneas*.lean from
# money-aeneas/src/raw.rs. Run inside `nix develop .#aeneas`.
set -euo pipefail

cd "$(dirname "$0")/../money-aeneas"
charon cargo --preset=aeneas --dest target/llbc
aeneas -backend lean -dest lean/MoneyAeneas target/llbc/money_aeneas.llbc
