"""core/state.py: load/save roundtrip (mapping, state, config)."""
from __future__ import annotations

import json

from core.state import load_config, load_mapping, load_state, save_config, save_mapping, save_state


def test_mapping_roundtrip(tmp_path):
    assert load_mapping(tmp_path) == {}
    mapping = {"a": {"url": "https://github.com/o/r", "branch": "dev"}}
    save_mapping(tmp_path, mapping)
    assert load_mapping(tmp_path) == mapping


def test_mapping_legacy_string_and_invalid(tmp_path):
    (tmp_path / "repos.json").write_text(json.dumps({"a": "https://github.com/o/r"}), encoding="utf-8")
    assert load_mapping(tmp_path) == {"a": {"url": "https://github.com/o/r"}}

    (tmp_path / "repos.json").write_text("not-json{{{", encoding="utf-8")
    assert load_mapping(tmp_path) == {}

    (tmp_path / "repos.json").write_text(json.dumps(["lista"]), encoding="utf-8")
    assert load_mapping(tmp_path) == {}


def test_state_roundtrip(tmp_path):
    assert load_state(tmp_path) == {}
    state = {"proj": {"local_sha": "abc123", "last_check": "2026-01-01"}}
    save_state(tmp_path, state)
    assert load_state(tmp_path) == state
    # arquivo mora em .ghreposync/state.json
    assert (tmp_path / ".ghreposync" / "state.json").exists()


def test_state_invalid_returns_empty(tmp_path):
    fp = tmp_path / ".ghreposync"
    fp.mkdir()
    (fp / "state.json").write_text("{{{", encoding="utf-8")
    assert load_state(tmp_path) == {}


def test_config_roundtrip_and_default(tmp_path):
    assert load_config(tmp_path) == {"zip_only": False, "backup": True}
    save_config(tmp_path, {"zip_only": True})
    assert load_config(tmp_path) == {"zip_only": True, "backup": True}
    save_config(tmp_path, {"zip_only": False, "backup": False})
    assert load_config(tmp_path) == {"zip_only": False, "backup": False}


def test_corrupt_state_quarantine_restores_bak(tmp_path):
    save_state(tmp_path, {"proj": {"dir_sha": "abc"}})
    fp = tmp_path / ".ghreposync" / "state.json"
    fp.write_text("{{{", encoding="utf-8")
    assert load_state(tmp_path) == {"proj": {"dir_sha": "abc"}}
    assert load_state(tmp_path) == {"proj": {"dir_sha": "abc"}}
    assert fp.exists()
    assert list(fp.parent.glob("state.json.corrupt-*"))


def test_corrupt_mapping_restores_bak(tmp_path):
    save_mapping(tmp_path, {"a": {"url": "https://github.com/o/r"}})
    fp = tmp_path / "repos.json"
    fp.write_text("not-json{{", encoding="utf-8")
    assert load_mapping(tmp_path) == {"a": {"url": "https://github.com/o/r"}}
    assert load_mapping(tmp_path) == {"a": {"url": "https://github.com/o/r"}}
    assert fp.exists()


def test_legacy_state_dir_read_only_base_fallback(tmp_path, monkeypatch):
    legacy = tmp_path / ".alldown"
    legacy.mkdir()
    (legacy / "state.json").write_text(json.dumps({"proj": {"dir_sha": "abc"}}), encoding="utf-8")
    (legacy / "config.json").write_text(json.dumps({"zip_only": True}), encoding="utf-8")

    def fail_replace(src, dst):
        raise OSError("rename não permitido")

    monkeypatch.setattr("core.state.os.replace", fail_replace)
    assert load_state(tmp_path) == {"proj": {"dir_sha": "abc"}}
    assert load_config(tmp_path) == {"zip_only": True, "backup": True}


def test_legacy_state_dir_is_migrated(tmp_path):
    legacy = tmp_path / ".alldown"
    legacy.mkdir()
    (legacy / "state.json").write_text(json.dumps({"proj": {"dir_sha": "abc"}}), encoding="utf-8")
    (legacy / "config.json").write_text(json.dumps({"zip_only": True, "backup": False}), encoding="utf-8")

    assert load_state(tmp_path) == {"proj": {"dir_sha": "abc"}}
    assert load_config(tmp_path) == {"zip_only": True, "backup": False}
    assert not legacy.exists()
    assert (tmp_path / ".ghreposync" / "state.json").exists()
    assert (tmp_path / ".ghreposync" / "config.json").exists()
