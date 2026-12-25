"""Modo remoto: auth de /api/*, login e compatibilidade de cookie/header."""
from __future__ import annotations

import pytest
from fastapi.testclient import TestClient

import app as appmod

TOKEN = "segredo-remoto-1234"


@pytest.fixture
def remote_env(monkeypatch):
    monkeypatch.setenv("GHREPOSYNC_ALLOW_REMOTE", "1")
    monkeypatch.setenv("GHREPOSYNC_REMOTE_TOKEN", TOKEN)
    monkeypatch.delenv("ALLDOWN_ALLOW_REMOTE", raising=False)


def _client() -> TestClient:
    return TestClient(appmod.app, base_url="http://127.0.0.1")


def test_health_exige_token_no_modo_remoto(remote_env):
    with _client() as client:
        denied = client.get("/api/health")
        assert denied.status_code == 401
        assert denied.headers.get("www-authenticate") == "Bearer"

        via_header = client.get("/api/health", headers={"X-RepoDeck-Token": TOKEN})
        assert via_header.status_code == 200
        assert via_header.json()["service"] == "GithubRepo-sync"
        via_legacy = client.get("/api/health", headers={"X-Ghreposync-Token": TOKEN})
        assert via_legacy.status_code == 200

        via_bearer = client.get("/api/health", headers={"Authorization": f"Bearer {TOKEN}"})
        assert via_bearer.status_code == 200


def test_cookie_legado_alldown_remote_continua_valido(remote_env):
    with _client() as client:
        response = client.get("/api/health", headers={"Cookie": f"alldown_remote={TOKEN}"})
        assert response.status_code == 200


def test_login_emite_cookie_novo_e_autoriza(remote_env):
    with _client() as client:
        bad = client.post("/api/auth", json={"token": "errado"})
        assert bad.status_code == 401

        response = client.post("/api/auth", json={"token": TOKEN})
        assert response.status_code == 200
        assert response.json() == {"ok": True}
        cookie = response.headers.get("set-cookie", "")
        assert "repodeck_remote=" in cookie
        assert "HttpOnly" in cookie
        assert "SameSite=Strict" in cookie

        assert client.get("/api/auth").json() == {"remote": True, "authenticated": True}
        assert client.get("/api/health").status_code == 200


def test_tray_port_open_envia_token_no_modo_remoto(remote_env, monkeypatch):
    import tray

    captured = {}

    class _Sock:
        def __enter__(self):
            return self

        def __exit__(self, *exc):
            return False

        def settimeout(self, _value):
            pass

        def connect(self, _addr):
            pass

    class _Resp:
        status = 200

        def __enter__(self):
            return self

        def __exit__(self, *exc):
            return False

        def read(self, _n):
            return b'{"ok":true}'

    monkeypatch.setattr(tray.socket, "socket", lambda: _Sock())

    def fake_urlopen(request, timeout=0):
        captured["request"] = request
        return _Resp()

    monkeypatch.setattr(tray.urllib.request, "urlopen", fake_urlopen)
    assert tray.port_open() is True
    headers = {k.lower(): v for k, v in captured["request"].headers.items()}
    assert headers.get("x-ghreposync-token") == TOKEN
