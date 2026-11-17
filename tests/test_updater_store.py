"""Updater desacoplado de state.json: a persistência entra por `store`.

O adaptador padrão continua delegando aos globais de `upd` (testes antigos
intactos); aqui provamos que um store falso substitui a persistência real.
"""
from __future__ import annotations

import zipfile
from contextlib import contextmanager
from pathlib import Path

import core.updater as upd


def _zip(path: Path, files: dict[str, str]) -> Path:
    with zipfile.ZipFile(path, "w") as archive:
        for name, text in files.items():
            archive.writestr(name, text.encode())
    return path


class FakeStore:
    def __init__(self) -> None:
        self.loads = 0
        self.saved: list[dict] = []
        self.state: dict[str, dict] = {}

    @contextmanager
    def locked(self, base: Path):
        yield

    def load(self, base: Path) -> dict[str, dict]:
        self.loads += 1
        return self.state

    def save(self, base: Path, state: dict[str, dict]) -> None:
        self.saved.append(dict(state))


def test_replace_zip_usa_store_injetado(tmp_path):
    src = _zip(tmp_path / "src.zip", {"newroot/new.txt": "new"})
    store = FakeStore()

    out = upd.replace_zip_file(tmp_path, "proj", src, store=store)

    assert out["name"] == "proj"
    assert store.loads == 1
    assert len(store.saved) == 1
    assert "proj" in store.saved[0]
    assert "zip_backup_path" in store.saved[0]["proj"]
