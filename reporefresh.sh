#!/usr/bin/env bash
# Compatibilidade: nome antigo do lançador. O nome atual é githubreposync.sh.
set -euo pipefail
exec "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/githubreposync.sh" "$@"
