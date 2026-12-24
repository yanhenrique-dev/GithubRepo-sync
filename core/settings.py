"""Leitura validada das variáveis de ambiente.

Antes cada módulo lia `os.getenv(...)` direto; uma variável inválida (porta
"abc", ALLDOWN_ALLOW_REMOTE=sim) só explodia na hora de usar. Aqui validamos
uma vez no boot e falhamos cedo com mensagem clara — nunca logamos o valor do
token (só "configurado"/"ausente").
"""
from __future__ import annotations

import os
from pathlib import Path

_TRUE = {"1"}
_REMOTE_VALUES = {"0", "1"}


def github_token() -> str:
    return os.getenv("GITHUB_TOKEN", "").strip()


def allow_remote() -> bool:
    raw = os.getenv("ALLDOWN_ALLOW_REMOTE", "0").strip()
    if raw not in _REMOTE_VALUES:
        raise SystemExit(f"ALLDOWN_ALLOW_REMOTE deve ser '0' ou '1', recebido {raw!r}")
    return raw == "1"


def reporefresh_port() -> int:
    raw = os.getenv("REPOREFRESH_PORT", os.getenv("ALLDOWN_PORT"))
    if raw is None or not str(raw).strip():
        return 8000
    try:
        port = int(str(raw).strip())
    except ValueError:
        raise SystemExit(f"Porta inválida: {raw!r}")
    if not 1024 <= port <= 65535:
        raise SystemExit(f"Porta fora de 1024-65535: {port}")
    return port


def log_file() -> Path | None:
    raw = os.getenv("ALLDOWN_LOG_FILE", "").strip()
    return Path(raw).expanduser() if raw else None


def validate() -> None:
    """Chamado cedo no boot: falha com SystemExit se algo estiver malformado."""
    allow_remote()
    reporefresh_port()
    token = github_token()
    if token and any(c.isspace() for c in token):
        raise SystemExit("GITHUB_TOKEN malformado: contém espaços")
    lf = log_file()
    if lf is not None:
        try:
            lf.parent.mkdir(parents=True, exist_ok=True)
        except OSError as exc:
            raise SystemExit(f"ALLDOWN_LOG_FILE inválido: {exc}")
