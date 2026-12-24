"""Caso de uso: atualizar uma cópia para o commit remoto verificado.

O lock por nome (`_update_lock`) continua sendo adquirido pela rota HTTP, que
serializa updates concorrentes antes de chamar aqui.
"""
from __future__ import annotations

from pathlib import Path

from core import progress
from core.application.deps import AppDeps
from core.application.errors import (
    InvalidTokenError,
    RateLimitedError,
    RemoteBranchMissing,
    RemoteFailed,
    RemoteTimeout,
    ScanInvalid,
    UnmappedRepo,
    UpdateFailed,
)


async def update_artifact(base: Path, name: str, deps: AppDeps) -> dict:
    try:
        items = {i["name"]: i for i in await deps.to_thread(deps.scan_base, base)}
    except ValueError as exc:
        raise ScanInvalid(str(exc)) from exc
    it = items.get(name)
    if it is None or not it["mapped"]:
        raise UnmappedRepo(f"{name} não mapeado para GitHub.")

    try:
        remote, branch = await deps.resolve_with_fallback(it, deps.update_remote_timeout)
        deps.persist_branch(base, it, branch)
    except TimeoutError as exc:
        raise RemoteTimeout("Tempo esgotado consultando GitHub.") from exc
    except (InvalidTokenError, RateLimitedError):
        raise  # tipados (401/429): a rota traduz com Retry-After
    except ValueError as exc:
        raise RemoteBranchMissing(f"Falha ao consultar GitHub: branch {it['branch']} não existe.") from exc
    except Exception as exc:  # noqa: BLE001
        raise RemoteFailed(f"Falha ao consultar GitHub: {exc}") from exc

    with deps.state_lock(base):
        config = deps.load_config(base)
        zip_only = config["zip_only"]
        make_backup = config["backup"]

    try:
        stats: dict = {"remote_sha": remote["remote_sha"]}
        if zip_only:
            res = await deps.to_thread(
                deps.update_zip_only,
                base,
                name,
                remote["zipball_url"],
                deps.token,
                make_backup,
                stats,
            )
        else:
            res = await deps.to_thread(
                deps.update_one,
                base,
                name,
                it["owner"],
                it["repo"],
                branch,
                remote["zipball_url"],
                deps.token,
                make_backup,
                stats,
            )
        res.update(stats)
        res["speed_bps"] = deps.speed_of(stats)
    except Exception as exc:  # noqa: BLE001
        progress.clear(name)
        raise UpdateFailed(f"Falha ao atualizar: {exc}") from exc

    # phase "done" já foi marcado pelo download; remove o registro para não
    # acumular entradas entre sessões de atualização.
    progress.clear(name)
    deps.invalidate_remote(it["owner"], it["repo"], branch)  # type: ignore[arg-type]
    with deps.state_lock(base):
        state = deps.load_state(base)
        if deps.local_sha_for(state, name, zip_only) != remote["remote_sha"]:
            deps.set_local_sha(state, name, remote["remote_sha"], zip_only=zip_only)
            deps.save_state(base, state)

    deps.log(
        f"UPDATE {name} OK backup={res['backup']} "
        f"dl={res.get('download_bytes') or '?'}B "
        f"{res.get('speed_bps') or '?'}B/s "
        f"old={res.get('old_bytes') or '?'}B new={res.get('new_bytes') or '?'}B"
    )
    return {"ok": True, **res, "remote_sha": remote["remote_sha"], "zip_only": zip_only}
