#!/usr/bin/env bash
# Gate local do RepoDeck: roda todas as verificações antes do merge.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [ -f "$HOME/.cargo/env" ]; then source "$HOME/.cargo/env"; fi

echo "==> cargo fmt"
cargo fmt --all -- --check

echo "==> cargo clippy"
cargo clippy --workspace --all-targets -- -D warnings

echo "==> cargo test (workspace)"
cargo test --workspace

echo "==> dual-run Python v1 x Rust v2"
cargo build -p repodeck-server
.venv/bin/python scripts/dual_run/dual_run.py

echo "==> empacotamento Linux + layout macOS (debug)"
cargo build -p repodeck-desktop
packaging/linux/package.sh target/debug/repodeck
packaging/macos/package.sh target/debug/repodeck

echo "==> v1 Python"
.venv/bin/python -m pytest tests/ -q

echo "==> v1 JS"
node --test tests/js/*.test.mjs

echo "==> v1 lint/type/js syntax"
.venv/bin/ruff check app.py core tray.py tests/
.venv/bin/pyright --pythonpath .venv/bin/python app.py core tray.py
for f in static/core.js static/api.js static/app.js static/theme.js; do node --check "$f"; done

echo "==> CUTOVER CHECK OK"