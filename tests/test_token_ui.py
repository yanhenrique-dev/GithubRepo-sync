"""Token configurado pela interface: salvar/remover sem expor o valor."""
from __future__ import annotations

import os

from fastapi.testclient import TestClient

import app as appmod
import core.settings as settings


def _client() -> TestClient:
    return TestClient(appmod.app, base_url="http://127.0.0.1")


def test_salvar_token_escreve_env_e_nao_devolve_valor(tmp_path, monkeypatch):
    env = tmp_path / ".env"
    env.write_text("GHREPOSYNC_PORT=8000\nGITHUB_TOKEN=\n", encoding="utf-8")
    monkeypatch.setattr(settings, "_ENV_PATH", env)
    monkeypatch.setenv("GITHUB_TOKEN", "")

    with _client() as client:
        response = client.post("/api/token", json={"token": "ghp_abc123"})

    assert response.status_code == 200
    assert response.json() == {"ok": True}
    assert "ghp_abc123" not in response.text
    text = env.read_text(encoding="utf-8")
    assert "GITHUB_TOKEN=ghp_abc123" in text
    assert "GHREPOSYNC_PORT=8000" in text
    assert os.environ["GITHUB_TOKEN"] == "ghp_abc123"


def test_remover_token_limpa_env_e_memoria(tmp_path, monkeypatch):
    env = tmp_path / ".env"
    env.write_text("GITHUB_TOKEN=ghp_abc123\nGHREPOSYNC_HOST=127.0.0.1\n", encoding="utf-8")
    monkeypatch.setattr(settings, "_ENV_PATH", env)
    monkeypatch.setenv("GITHUB_TOKEN", "ghp_abc123")

    with _client() as client:
        response = client.delete("/api/token")

    assert response.status_code == 200
    text = env.read_text(encoding="utf-8")
    assert "GITHUB_TOKEN" not in text
    assert "GHREPOSYNC_HOST=127.0.0.1" in text
    assert os.getenv("GITHUB_TOKEN", "") == ""


def test_token_com_espaco_e_rejeitado(tmp_path, monkeypatch):
    monkeypatch.setattr(settings, "_ENV_PATH", tmp_path / ".env")
    monkeypatch.setenv("GITHUB_TOKEN", "")

    with _client() as client:
        response = client.post("/api/token", json={"token": "ghp_abc 123"})

    assert response.status_code == 400
    assert "inválido" in response.json()["detail"].lower()
    assert not (tmp_path / ".env").exists()
