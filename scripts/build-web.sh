#!/usr/bin/env bash
# Build the DamaLab web app and its dedicated solver Web Worker.
#
# Usage: scripts/build-web.sh [extra trunk build args, e.g. --release]
# Requires: rust target wasm32-unknown-unknown, wasm-bindgen CLI matching
# Cargo.lock (0.2.131), and Trunk 0.22.3.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if ! rustup target list --installed | grep -q '^wasm32-unknown-unknown$'; then
  echo "error: rust target wasm32-unknown-unknown is not installed" >&2
  exit 1
fi

WASM_BINDGEN="${WASM_BINDGEN:-}"
if [ -z "$WASM_BINDGEN" ]; then
  if command -v wasm-bindgen >/dev/null 2>&1; then
    WASM_BINDGEN="$(command -v wasm-bindgen)"
  elif [ -x "$HOME/.cache/trunk/wasm-bindgen-0.2.131/wasm-bindgen" ]; then
    WASM_BINDGEN="$HOME/.cache/trunk/wasm-bindgen-0.2.131/wasm-bindgen"
  else
    echo "error: wasm-bindgen 0.2.131 not found; set WASM_BINDGEN or install wasm-bindgen-cli 0.2.131" >&2
    exit 1
  fi
fi

cargo build -p sim-view --bin damalab-solver-worker --target wasm32-unknown-unknown --release

rm -rf crates/sim-app/worker-dist
mkdir -p crates/sim-app/worker-dist
"$WASM_BINDGEN" \
  --target no-modules \
  --out-dir crates/sim-app/worker-dist \
  --out-name solver_worker \
  target/wasm32-unknown-unknown/release/damalab-solver-worker.wasm

(
  cd crates/sim-app
  trunk build "$@"
)
