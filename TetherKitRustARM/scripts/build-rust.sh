#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "==> Building TetherKitRustARM Rust workspace (aarch64-apple-darwin, release)"
cargo build --release --target aarch64-apple-darwin
cargo test --target aarch64-apple-darwin

echo "==> Rust build & tests complete:"
ls -lh target/aarch64-apple-darwin/release/libtether_core.dylib \
       target/aarch64-apple-darwin/release/tetherkitrustarm-helperd
