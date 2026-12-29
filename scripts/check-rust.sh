#!/usr/bin/env bash
# Rust quality gates. Run before calling any Rust change done.
set -euo pipefail
cd "$(dirname "$0")/../src-tauri"
cargo fmt --all --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-features
