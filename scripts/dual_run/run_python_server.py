#!/usr/bin/env python3
"""Sobe o servidor v1 (FastAPI) apontando para o mock GitHub do dual-run.

Não altera o código v1: apenas define `core.github.API` e substitui
`core.updater.download_zip` para copiar o ZIP de fixture compartilhado.
"""
from __future__ import annotations

import os
import shutil
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
WORKDIR = Path(os.environ["REPODECK_DUAL_WORKDIR"])
DOWNLOAD_FILE = Path(os.environ["REPODECK_DUAL_DOWNLOAD_FILE"])
API_BASE = os.environ["REPODECK_DUAL_API_BASE"]
PORT = int(os.environ["REPODECK_DUAL_PORT"])

sys.path.insert(0, str(REPO_ROOT))
os.chdir(WORKDIR)
os.environ.pop("REPODECK_DUAL_WORKDIR", None)

import core.github as gh  # noqa: E402
import core.updater as updater_module  # noqa: E402

gh.API = API_BASE


def fake_download_zip(
    url,  # noqa: ANN001, ARG001
    token="",  # noqa: ANN001, ARG001
    stats=None,  # noqa: ANN001
    tmp_parent=None,  # noqa: ANN001
    progress_name=None,  # noqa: ANN001
):
    from core import progress

    if progress_name:
        progress.start(progress_name)
    parent = str(tmp_parent) if tmp_parent else None
    tmpdir = Path(tempfile.mkdtemp(prefix=".ghreposync-", dir=parent))
    tmp = tmpdir / "src.zip"
    shutil.copyfile(DOWNLOAD_FILE, tmp)
    size = tmp.stat().st_size
    if stats is not None:
        stats["download_bytes"] = size
        stats["download_secs"] = 1.0
    if progress_name:
        progress.update(progress_name, size, size)
        progress.finish(progress_name)
    return tmp


updater_module.download_zip = fake_download_zip

import uvicorn  # noqa: E402
from app import app  # noqa: E402

uvicorn.run(
    app,
    host="127.0.0.1",
    port=PORT,
    log_level="warning",
    access_log=False,
)
