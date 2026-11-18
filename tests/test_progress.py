"""Progresso de download exposto à UI (estado volátil, sem persistência)."""
from __future__ import annotations

from fastapi.testclient import TestClient

import app as appmod
from core import progress


def test_registro_e_percentual():
    progress.clear("repo")
    progress.start("repo", total=1000)
    progress.update("repo", 250, 1000)

    info = progress.current()
    assert info["active"] is True
    assert info["name"] == "repo"
    assert info["downloaded"] == 250
    assert info["total"] == 1000
    assert info["percent"] == 25.0
    progress.clear("repo")


def test_sem_total_nao_tem_percentual():
    progress.clear("repo")
    progress.start("repo")
    progress.update("repo", 512)

    info = progress.current()
    assert info["active"] is True
    assert info["total"] is None
    assert info["percent"] is None
    progress.clear("repo")


def test_concluido_nao_aparece_como_ativo():
    progress.clear("repo")
    progress.start("repo", 100)
    progress.update("repo", 100, 100)
    progress.finish("repo")

    assert progress.current() == {"active": False}
    progress.clear("repo")


def test_endpoint_devolve_contrato():
    progress.clear("repo")
    progress.start("repo", 200)
    progress.update("repo", 50, 200)
    try:
        with TestClient(appmod.app, base_url="http://127.0.0.1") as client:
            response = client.get("/api/progress")
        assert response.status_code == 200
        body = response.json()
        assert body["active"] is True
        assert body["name"] == "repo"
        assert body["percent"] == 25.0
    finally:
        progress.clear("repo")


def test_endpoint_sem_download():
    with TestClient(appmod.app, base_url="http://127.0.0.1") as client:
        body = client.get("/api/progress").json()
    assert body["active"] is False
    assert body["name"] is None
