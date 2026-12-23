#!/usr/bin/env bash
# Builds the Rust core for the browser into web/src/lib/wasm (not committed).
# Requires wasm-bindgen-cli in the exact version pinned in Cargo.toml.
# Usage: scripts/build-wasm.sh [cargo profile, default: release]
set -euo pipefail
cd "$(dirname "$0")/.."

profile="${1:-release}"
target=wasm32-unknown-unknown

cargo build --locked -p kisi-wasm --target "$target" --profile "$profile"
wasm-bindgen "${CARGO_TARGET_DIR:-target}/$target/$profile/kisi_wasm.wasm" \
  --target web --remove-name-section --out-dir web/src/lib/wasm --out-name kisi
