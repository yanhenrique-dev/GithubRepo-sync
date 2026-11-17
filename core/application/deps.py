"""Conjunto concreto de colaboradores dos casos de uso.

Montado pela camada HTTP a partir dos globais de `app.py`. Isso preserva os
pontos de monkeypatch dos testes existentes (`appmod.scan_base`, `fetch_remote`,
`update_one`, `CHECK_ONE_TIMEOUT`, ...): a rota lê o global **no momento da
chamada** e injeta o valor no caso de uso.
"""
from __future__ import annotations

import asyncio
from collections.abc import Awaitable, Callable
from contextlib import AbstractContextManager
from dataclasses import dataclass
from pathlib import Path
from typing import Any


@dataclass(frozen=True)
class AppDeps:
    # Discovery
    scan_base: Callable[[Path], list[dict]]
    artifact_exists: Callable[..., bool]
    parse_github_url: Callable[[str], tuple[str, str] | None]

    # RepoStore
    load_mapping: Callable[[Path], dict[str, dict]]
    save_mapping: Callable[[Path, dict[str, dict]], None]
    load_state: Callable[[Path], dict[str, dict]]
    save_state: Callable[[Path, dict[str, dict]], None]
    load_config: Callable[[Path], dict[str, Any]]
    state_lock: Callable[[Path], AbstractContextManager[Any]]
    local_sha_for: Callable[..., str | None]
    set_local_sha: Callable[..., dict]
    can_rollback: Callable[..., bool]

    # Remote
    fetch_remote: Callable[..., Awaitable[dict]]
    repo_default_branch: Callable[..., Awaitable[str | None]]
    invalidate_remote: Callable[..., None]
    resolve_with_fallback: Callable[..., Awaitable[tuple[dict, str]]]
    persist_branch: Callable[..., None]

    # ArtifactStore
    update_one: Callable[..., dict]
    update_zip_only: Callable[..., dict]
    speed_of: Callable[[dict], float | None]

    # Infra
    log: Callable[[str], None]
    to_thread: Callable[..., Awaitable[Any]] = asyncio.to_thread
    token: str = ""
    check_timeout: float = 60.0
    max_check_items: int = 1000
    update_remote_timeout: float = 30.0
