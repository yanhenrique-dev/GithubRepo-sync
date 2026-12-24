"""core/settings.py: env inválida falha cedo com SystemExit e mensagem clara."""
from __future__ import annotations

import pytest

from core import settings


def test_allow_remote_default_e_valores(monkeypatch):
    monkeypatch.delenv("ALLDOWN_ALLOW_REMOTE", raising=False)
    assert settings.allow_remote() is False
    monkeypatch.setenv("ALLDOWN_ALLOW_REMOTE", "1")
    assert settings.allow_remote() is True
    monkeypatch.setenv("ALLDOWN_ALLOW_REMOTE", "sim")
    with pytest.raises(SystemExit, match="ALLDOWN_ALLOW_REMOTE"):
        settings.allow_remote()


def test_reporefresh_port(monkeypatch):
    monkeypatch.delenv("REPOREFRESH_PORT", raising=False)
    monkeypatch.delenv("ALLDOWN_PORT", raising=False)
    assert settings.reporefresh_port() == 8000
    monkeypatch.setenv("REPOREFRESH_PORT", "8123")
    assert settings.reporefresh_port() == 8123
    monkeypatch.setenv("REPOREFRESH_PORT", "abc")
    with pytest.raises(SystemExit, match="Porta inválida"):
        settings.reporefresh_port()
    monkeypatch.setenv("REPOREFRESH_PORT", "80")
    with pytest.raises(SystemExit, match="1024-65535"):
        settings.reporefresh_port()


def test_validate_token_com_espacos_falha(monkeypatch):
    monkeypatch.setenv("GITHUB_TOKEN", "gh p_123")
    with pytest.raises(SystemExit, match="GITHUB_TOKEN"):
        settings.validate()


def test_log_file_default_none(monkeypatch, tmp_path):
    monkeypatch.delenv("ALLDOWN_LOG_FILE", raising=False)
    assert settings.log_file() is None
    monkeypatch.setenv("ALLDOWN_LOG_FILE", str(tmp_path / "sub" / "log.txt"))
    monkeypatch.delenv("GITHUB_TOKEN", raising=False)
    settings.validate()  # cria o diretório pai sem falhar
    assert (tmp_path / "sub").is_dir()
