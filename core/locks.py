"""Helper compartilhado de evicção dos registros de lock com bound.

Três registros (HTTP async, updater, state) tinham o mesmo loop de evicção
copiado. A semântica de cada um permanece diferente: só o registry async pode
consultar `locked()`; RLock não expõe estado publicamente, então evicta o mais
antigo (ordem de inserção do dict).
"""
from __future__ import annotations

from collections.abc import Callable
from typing import TypeVar

_T = TypeVar("_T")


def prune_registry(
    registry: dict[str, _T],
    limit: int,
    *,
    free: Callable[[_T], bool] | None = None,
) -> None:
    """Remove até `excess` entradas elegíveis quando o registry atinge o limite.

    `free` filtra entradas que podem ser descartadas com segurança. Sem `free`,
    remove as mais antigas — comportamento dos registros de RLock.
    """
    excess = len(registry) - limit + 1
    if excess <= 0:
        return
    candidates = [key for key, value in list(registry.items()) if free is None or free(value)]
    for key in candidates[:excess]:
        registry.pop(key, None)
