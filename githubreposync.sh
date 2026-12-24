#!/usr/bin/env bash
# GithubRepo-sync: lançador robusto (auto-reparável).
#
# Uso:  ./githubreposync.sh [porta]
#       GHREPOSYNC_PORT=8123 ./githubreposync.sh
#
# O que faz:
#   1. Resolve o diretório do script (funciona de qualquer pasta).
#   2. Garante um .venv íntegro com as dependências de requirements.txt.
#      Se o .venv estiver quebrado (python ausente, pip faltando ou pacotes
#      não importáveis), ele é recriado do zero — sem intervenção manual.
#   3. Sobe o servidor/ícone na bandeja via tray.py, repassando a porta.
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$DIR"

PYTHON_BIN="${PYTHON_BIN:-}"
if [ -z "$PYTHON_BIN" ]; then
  for candidate in python3 python; do
    if command -v "$candidate" >/dev/null 2>&1; then
      PYTHON_BIN="$(command -v "$candidate")"
      break
    fi
  done
fi
if [ -z "$PYTHON_BIN" ]; then
  echo "GithubRepo-sync: nenhum interpretador Python encontrado (python3/python)." >&2
  exit 1
fi

VENV="$DIR/.venv/bin/python"

# Sem o typelib AyatanaAppIndicator3, o pystray aborta a resolução de backend
# com ValueError e cai no backend fictício (sem ícone/menu). Forçar GTK também
# mantém a checagem de saúde abaixo válida.
export PYSTRAY_BACKEND="${PYSTRAY_BACKEND:-gtk}"

venv_utilizavel() {
  [ -x "$VENV" ] && "$VENV" -c 'pass' >/dev/null 2>&1
}

venv_saudavel() {
  venv_utilizavel || return 1
  "$VENV" -c 'import fastapi, uvicorn, httpx, pydantic, dotenv, pystray, PIL' \
    >/dev/null 2>&1
}

preparar_venv() {
  echo "GithubRepo-sync: preparando ambiente virtual (.venv)..."
  if ! venv_utilizavel; then
    # Interpretador ausente ou quebrado (ex.: venv criado noutro caminho):
    # descarta o venv inútil e recria do zero.
    echo "GithubRepo-sync: recriando .venv (interpretador inválido)..."
    rm -rf "$DIR/.venv"
    "$PYTHON_BIN" -m venv "$DIR/.venv" || {
      echo "GithubRepo-sync: falha ao criar .venv (instale python3-venv)." >&2
      exit 1
    }
  fi
  if ! "$VENV" -m pip --version >/dev/null 2>&1; then
    "$VENV" -m ensurepip --upgrade >/dev/null 2>&1 || true
  fi
  "$VENV" -m pip install --quiet --upgrade pip >/dev/null 2>&1 || true
  "$VENV" -m pip install --quiet -r "$DIR/requirements-tray.txt"
}

if ! venv_saudavel; then
  preparar_venv
  if ! venv_saudavel; then
    echo "GithubRepo-sync: .venv ainda inválido após a reparação." >&2
    exit 1
  fi
fi

exec "$VENV" "$DIR/tray.py" "$@"
