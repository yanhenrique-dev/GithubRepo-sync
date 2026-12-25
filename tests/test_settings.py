"""core/settings.py: env inválida falha cedo com SystemExit e mensagem clara."""
from __future__ import annotations

import pytest

from core import settings

_ENV_NAMES = (
    "REPODECK_ALLOW_REMOTE",
    "REPODECK_REMOTE_TOKEN",
    "REPODECK_PORT",
    "REPODECK_HOST",
    "REPODECK_LOG_FILE",
    "GHREPOSYNC_ALLOW_REMOTE",
    "ALLDOWN_ALLOW_REMOTE",
    "GHREPOSYNC_REMOTE_TOKEN",
    "ALLDOWN_REMOTE_TOKEN",
    "GHREPOSYNC_PORT",
    "REPOREFRESH_PORT",
    "ALLDOWN_PORT",
    "GHREPOSYNC_HOST",
    "ALLDOWN_HOST",
    "GHREPOSYNC_LOG_FILE",
    "ALLDOWN_LOG_FILE",
    "GITHUB_TOKEN",
)


@pytest.fixture(autouse=True)
def _clean_env(monkeypatch):
    for name in _ENV_NAMES:
        monkeypatch.delenv(name, raising=False)


def test_allow_remote_default_e_valores(monkeypatch):
    assert settings.allow_remote() is False
    monkeypatch.setenv("GHREPOSYNC_ALLOW_REMOTE", "1")
    assert settings.allow_remote() is True
    monkeypatch.setenv("GHREPOSYNC_ALLOW_REMOTE", "sim")
    with pytest.raises(SystemExit, match="GHREPOSYNC_ALLOW_REMOTE"):
        settings.allow_remote()


def test_allow_remote_aceita_variavel_legada(monkeypatch):
    monkeypatch.setenv("REPODECK_ALLOW_REMOTE", "1")
    assert settings.allow_remote() is True
    monkeypatch.setenv("ALLDOWN_ALLOW_REMOTE", "1")
    monkeypatch.delenv("REPODECK_ALLOW_REMOTE")
    assert settings.allow_remote() is True


def test_app_port(monkeypatch):
    assert settings.app_port() == 8000
    monkeypatch.setenv("REPODECK_PORT", "8123")
    assert settings.app_port() == 8123
    monkeypatch.delenv("REPODECK_PORT")
    monkeypatch.setenv("GHREPOSYNC_PORT", "8123")
    assert settings.app_port() == 8123
    monkeypatch.setenv("GHREPOSYNC_PORT", "abc")
    with pytest.raises(SystemExit, match="Porta inválida"):
        settings.app_port()
    monkeypatch.setenv("GHREPOSYNC_PORT", "80")
    with pytest.raises(SystemExit, match="1024-65535"):
        settings.app_port()


def test_app_port_aceita_variaveis_legadas(monkeypatch):
    monkeypatch.setenv("REPOREFRESH_PORT", "8123")
    assert settings.app_port() == 8123
    monkeypatch.delenv("REPOREFRESH_PORT")
    monkeypatch.setenv("ALLDOWN_PORT", "8124")
    assert settings.app_port() == 8124


def test_host_e_token_legados(monkeypatch):
    monkeypatch.setenv("ALLDOWN_HOST", "0.0.0.0")
    monkeypatch.setenv("ALLDOWN_REMOTE_TOKEN", "segredo-legado-1234")
    assert settings.host() == "0.0.0.0"
    assert settings.remote_token() == "segredo-legado-1234"


def test_validate_token_com_espacos_falha(monkeypatch):
    monkeypatch.setenv("GITHUB_TOKEN", "gh p_123")
    with pytest.raises(SystemExit, match="GITHUB_TOKEN"):
        settings.validate()


def test_log_file_default_none(monkeypatch, tmp_path):
    assert settings.log_file() is None
    monkeypatch.setenv("GHREPOSYNC_LOG_FILE", str(tmp_path / "sub" / "log.txt"))
    settings.validate()  # cria o diretório pai sem falhar
    assert (tmp_path / "sub").is_dir()
