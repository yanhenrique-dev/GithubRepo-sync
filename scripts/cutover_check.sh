#!/usr/bin/env bash
# Gate de cutover v2.0.0: roda todas as verificações locais antes do merge.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

source "$HOME/.cargo/env"

echo "==> cargo fmt"
cargo fmt --all -- --check

echo "==> cargo clippy"
cargo clippy --workspace --all-targets -- -D warnings

echo "==> cargo test (workspace)"
cargo test --workspace

echo "==> dual-run Python v1 x Rust v2"
cargo build -p ghs-server
.venv/bin/python scripts/dual_run/dual_run.py

echo "==> empacotamento Linux + layout macOS (debug)"
cargo build -p ghs-desktop
packaging/linux/package.sh target/debug/githubreposync
packaging/macos/package.sh target/debug/githubreposync

echo "==> v1 Python (201 testes)"
.venv/bin/python -m pytest tests/ -q

echo "==> v1 JS (54 testes)"
node --test tests/js/*.test.mjs

echo "==> CUTOVER CHECK OK"