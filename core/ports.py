"""Portas do backend — contratos estruturais dos colaboradores.

São `Protocol`s com atributos chamáveis: um `AppDeps` (core/application/deps.py)
satisfaz as quatro portas ao mesmo tempo, sem herança e sem biblioteca de DI.

A Regra da Dependência aqui: `application` conhece estas portas; `interface`
(app.py) monta o `AppDeps` com as funções concretas dos adapters. Nenhuma porta
menciona FastAPI, httpx ou pystray.
"""
from __future__ import annotations

from collections.abc import Awaitable, Callable
from contextlib import AbstractContextManager
from pathlib import Path
from typing import Any, Protocol


class RepoStore(Protocol):
    """Persistência local: repos.json, state.json, config.json."""

    load_mapping: Callable[[Path], dict[str, dict]]
    save_mapping: Callable[[Path, dict[str, dict]], None]
    load_state: Callable[[Path], dict[str, dict]]
    save_state: Callable[[Path, dict[str, dict]], None]
    load_config: Callable[[Path], dict[str, Any]]
    state_lock: Callable[[Path], AbstractContextManager[Any]]
    local_sha_for: Callable[..., str | None]
    set_local_sha: Callable[..., dict]
    can_rollback: Callable[..., bool]


class Remote(Protocol):
    """Consulta ao GitHub (fetch, branch padrão, sugestões, cota)."""

    fetch_remote: Callable[..., Awaitable[dict]]
    repo_default_branch: Callable[..., Awaitable[str | None]]
    invalidate_remote: Callable[..., None]
    resolve_with_fallback: Callable[..., Awaitable[tuple[dict, str]]]
    persist_branch: Callable[..., None]


class ArtifactStore(Protocol):
    """Troca transacional de pasta/ZIP e backup."""

    update_one: Callable[..., dict]
    update_zip_only: Callable[..., dict]
    rollback_one: Callable[..., dict]
    speed_of: Callable[[dict], float | None]


class Discovery(Protocol):
    """Descoberta de pastas/ZIPs e resolução de owner/repo."""

    scan_base: Callable[[Path], list[dict]]
    artifact_exists: Callable[..., bool]
    parse_github_url: Callable[[str], tuple[str, str] | None]
