"""Casos de uso chamáveis sem FastAPI — a razão de existir da camada application.

As dependências entram por `AppDeps`; nenhum monkeypatch de módulo é necessário
para testar check/update. Os testes antigos continuam valendo (a rota monta o
AppDeps a partir dos globais de app.py).
"""
from __future__ import annotations

import asyncio
from contextlib import nullcontext
from pathlib import Path

import pytest

from core.application.check import check_all
from core.application.deps import AppDeps
from core.application.errors import CheckLimitExceeded, RemoteTimeout, UnmappedRepo
from core.application.update import update_artifact

ITEM = {
    "name": "acme__widget",
    "mapped": True,
    "branch": "main",
    "owner": "acme",
    "repo": "widget",
    "github_url": "https://github.com/acme/widget",
    "local_dir": "/base/acme__widget",
}


def _deps(**overrides) -> AppDeps:
    values = dict(
        scan_base=lambda base: [dict(ITEM)],
        artifact_exists=lambda item, mode: True,
        parse_github_url=lambda url: ("acme", "widget"),
        load_mapping=lambda base: {},
        save_mapping=lambda base, mapping: None,
        load_state=lambda base: {},
        save_state=lambda base, state: None,
        load_config=lambda base: {"zip_only": False, "backup": True},
        state_lock=lambda base: nullcontext(),
        local_sha_for=lambda state, name, zip_only, *rest: "aaaaaaa",
        set_local_sha=lambda state, name, sha, zip_only=False: state,
        can_rollback=lambda base, state, name, mode: False,
        fetch_remote=None,
        repo_default_branch=None,
        invalidate_remote=lambda *args: None,
        resolve_with_fallback=None,
        persist_branch=lambda *args: None,
        update_one=None,
        update_zip_only=None,
        speed_of=lambda stats: 2.0,
        log=lambda message: None,
        token="ghp_fake",
        check_timeout=60.0,
        max_check_items=1000,
        update_remote_timeout=30.0,
    )
    values.update(overrides)
    return AppDeps(**values)


def test_check_all_e_puro_e_nao_importa_fastapi():
    async def resolve(item, timeout):
        return {"remote_sha": "bbbbbbb", "remote_message": "commit"}, "main"

    out = asyncio.run(check_all(Path("/base"), _deps(resolve_with_fallback=resolve)))
    assert out["path"] == "/base"
    assert len(out["items"]) == 1
    assert out["items"][0]["behind"] is True
    assert out["items"][0]["remote_sha"] == "bbbbbbb"


def test_check_all_erro_por_linha_nao_derruba_o_lote():
    async def resolve(item, timeout):
        raise TimeoutError

    out = asyncio.run(check_all(Path("/base"), _deps(resolve_with_fallback=resolve)))
    assert "Tempo esgotado" in out["items"][0]["error"]
    assert out["items"][0].get("behind") is None


def test_check_all_respeita_limite():
    with pytest.raises(CheckLimitExceeded):
        asyncio.run(check_all(Path("/base"), _deps(max_check_items=0)))


def test_update_artifact_sem_servidor():
    seen: dict = {}

    async def resolve(item, timeout):
        return {"remote_sha": "bbbbbbb", "zipball_url": "https://codeload.test/x.zip"}, "main"

    def fake_update(base, name, owner, repo, branch, url, token, backup, stats):
        stats.update(download_bytes=10, old_bytes=1, new_bytes=2)
        seen.update(name=name, token=token, branch=branch)
        return {"ok": True, "name": name, "backup": "/base/x.bak", "path": base / "x"}

    out = asyncio.run(
        update_artifact(
            Path("/base"),
            "acme__widget",
            _deps(resolve_with_fallback=resolve, update_one=fake_update),
        )
    )
    assert out["remote_sha"] == "bbbbbbb"
    assert out["speed_bps"] == 2.0
    assert seen == {"name": "acme__widget", "token": "ghp_fake", "branch": "main"}


def test_update_artifact_timeout_vira_erro_de_dominio():
    async def resolve(item, timeout):
        raise TimeoutError

    with pytest.raises(RemoteTimeout) as info:
        asyncio.run(
            update_artifact(Path("/base"), "acme__widget", _deps(resolve_with_fallback=resolve))
        )
    assert str(info.value) == "Tempo esgotado consultando GitHub."
    assert info.value.status == 504


def test_update_artifact_rejeita_item_nao_mapeado():
    with pytest.raises(UnmappedRepo):
        asyncio.run(update_artifact(Path("/base"), "acme__widget", _deps(scan_base=lambda base: [])))
