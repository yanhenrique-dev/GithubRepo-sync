"""Progresso de download em memória, por repositório.

Não é persistido: serve só para a UI mostrar "baixando 1,8 / 4,2 MB" enquanto
o update está em voo. O lock por nome do updater já garante um download por
repo por vez; o registry é protegido por um lock próprio para leitura segura
pela rota de polling.
"""
from __future__ import annotations

import threading
import time
from dataclasses import dataclass


@dataclass
class Progress:
    name: str
    phase: str = "downloading"  # downloading | done | error
    downloaded: int = 0
    total: int | None = None
    updated_at: float = 0.0


_lock = threading.Lock()
_items: dict[str, Progress] = {}


def start(name: str, total: int | None = None) -> None:
    with _lock:
        _items[name] = Progress(name=name, total=total or None, updated_at=time.monotonic())


def update(name: str, downloaded: int, total: int | None = None) -> None:
    with _lock:
        entry = _items.get(name)
        if entry is None:
            return
        entry.downloaded = downloaded
        if total:
            entry.total = total
        entry.updated_at = time.monotonic()


def finish(name: str) -> None:
    with _lock:
        entry = _items.get(name)
        if entry is not None:
            entry.phase = "done"
            entry.updated_at = time.monotonic()


def fail(name: str) -> None:
    with _lock:
        entry = _items.get(name)
        if entry is not None:
            entry.phase = "error"
            entry.updated_at = time.monotonic()


def clear(name: str) -> None:
    with _lock:
        _items.pop(name, None)


def reset() -> None:
    """Usado em testes para isolar o registry entre casos."""
    with _lock:
        _items.clear()


def current() -> dict:
    """Progresso ativo mais recente, ou nenhum (a UI só mostra um por vez)."""
    with _lock:
        active = [p for p in reversed(list(_items.values())) if p.phase == "downloading"]
    if not active:
        return {"active": False}
    p = active[0]
    percent = None
    if p.total and p.total > 0:
        percent = min(100.0, round(p.downloaded * 100 / p.total, 1))
    return {
        "active": True,
        "name": p.name,
        "phase": p.phase,
        "downloaded": p.downloaded,
        "total": p.total,
        "percent": percent,
    }
