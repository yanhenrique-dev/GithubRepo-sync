"""Leitura validada das variáveis de ambiente.

Antes cada módulo lia `os.getenv(...)` direto; uma variável inválida (porta
"abc", ALLDOWN_ALLOW_REMOTE=sim) só explodia na hora de usar. Aqui validamos
uma vez no boot e falhamos cedo com mensagem clara — nunca logamos o valor do
token (só "configurado"/"ausente").
"""
from __future__ import annotations

import os
import re
from pathlib import Path

_TRUE = {"1"}
_REMOTE_VALUES = {"0", "1"}
_ENV_PATH = Path(__file__).resolve().parent.parent / ".env"
_TOKEN_RE = re.compile(r"[A-Za-z0-9_-]{1,255}\Z")


def github_token() -> str:
    return os.getenv("GITHUB_TOKEN", "").strip()


def _read_env_lines() -> list[str]:
    try:
        if _ENV_PATH.is_symlink():
            return []
        return _ENV_PATH.read_text(encoding="utf-8").splitlines()
    except OSError:
        return []


def _write_env_lines(lines: list[str]) -> None:
    """Escreve .env de forma atômica, com permissão 0600 (só o dono lê)."""
    tmp = _ENV_PATH.with_name(".env.tmp")
    with open(tmp, "w", encoding="utf-8") as fh:
        os.chmod(tmp, 0o600)
        fh.write("\n".join(line for line in lines if line.strip()).rstrip() + "\n")
    os.replace(tmp, _ENV_PATH)
    os.chmod(_ENV_PATH, 0o600)


def _set_env_value(lines: list[str], key: str, value: str | None) -> list[str]:
    out: list[str] = []
    found = False
    for line in lines:
        stripped = line.strip()
        if not stripped or stripped.startswith("#") or "=" not in line:
            out.append(line)
            continue
        name = stripped.split("=", 1)[0].strip()
        if name == key:
            found = True
            if value is not None:
                out.append(f"{key}={value}")
        else:
            out.append(line)
    if not found and value is not None:
        out.append(f"{key}={value}")
    return out


def set_github_token(token: str) -> None:
    """Salva o PAT no .env local e aplica imediatamente ao processo atual.

    Nunca loga nem devolve o valor. Rejeita qualquer caractere que pudesse
    quebrar o .env (espaços, quebras de linha, aspas, '#').
    """
    raw = str(token).strip()
    if not _TOKEN_RE.fullmatch(raw):
        raise ValueError("Token inválido: use letras, números, _ e - (sem espaços).")
    _write_env_lines(_set_env_value(_read_env_lines(), "GITHUB_TOKEN", raw))
    os.environ["GITHUB_TOKEN"] = raw


def clear_github_token() -> None:
    """Remove o token do .env e do ambiente em memória."""
    _write_env_lines(_set_env_value(_read_env_lines(), "GITHUB_TOKEN", None))
    os.environ.pop("GITHUB_TOKEN", None)


def allow_remote() -> bool:
    raw = os.getenv("ALLDOWN_ALLOW_REMOTE", "0").strip()
    if raw not in _REMOTE_VALUES:
        raise SystemExit(f"ALLDOWN_ALLOW_REMOTE deve ser '0' ou '1', recebido {raw!r}")
    return raw == "1"


def remote_token() -> str:
    """Segredo compartilhado exigido nas chamadas /api/* quando remoto."""
    return os.getenv("ALLDOWN_REMOTE_TOKEN", "").strip()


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
    if allow_remote() and not re.fullmatch(r"[A-Za-z0-9_-]{16,255}", remote_token()):
        raise SystemExit(
            "ALLDOWN_ALLOW_REMOTE=1 exige ALLDOWN_REMOTE_TOKEN de 16+ caracteres "
            "(letras, números, _ ou -): segredo compartilhado das chamadas /api/*."
        )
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
