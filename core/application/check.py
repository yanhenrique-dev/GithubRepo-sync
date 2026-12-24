"""Caso de uso: checar todas as cópias mapeadas contra o GitHub.

Antes vivia dentro de `api_check` (~80 linhas na camada HTTP). Erros por linha
continuam sendo devolvidos como `error` no item — o caller nunca recebe uma
exceção por repo lento/quebrado.
"""
from __future__ import annotations

import asyncio
import time
from datetime import UTC, datetime
from pathlib import Path

from core.application.deps import AppDeps
from core.application.errors import CheckLimitExceeded, ScanInvalid


async def check_all(base: Path, deps: AppDeps) -> dict:
    try:
        items = [i for i in await deps.to_thread(deps.scan_base, base) if i["mapped"]]
    except ValueError as exc:
        raise ScanInvalid(str(exc)) from exc
    if len(items) > deps.max_check_items:
        raise CheckLimitExceeded(f"Limite de {deps.max_check_items} repos por check excedido.")
    if not items:
        return {"path": str(base), "items": []}

    with deps.state_lock(base):
        check_config = deps.load_config(base)
    zip_only = check_config["zip_only"]
    sem = asyncio.Semaphore(5)

    async def _one(it: dict) -> dict:
        async with sem:
            t0 = time.monotonic()
            try:
                remote, resolved_branch = await deps.resolve_with_fallback(it, deps.check_timeout)
                remote = {**remote, "branch": resolved_branch}
                deps.persist_branch(base, it, resolved_branch)

                with deps.state_lock(base):
                    current_state = deps.load_state(base)
                mode = zip_only
                selected_exists = deps.artifact_exists(it, mode)
                other_exists = deps.artifact_exists(it, not mode)
                local_sha = deps.local_sha_for(
                    current_state, it["name"], mode, other_exists, selected_exists
                )
                elapsed = time.monotonic() - t0
                if elapsed > 10:
                    deps.log(f"CHECK lento: {it['name']} levou {elapsed:.1f}s.")

                merged = {
                    **it,
                    **remote,
                    "local_sha": local_sha,
                    "behind": local_sha != remote["remote_sha"] if selected_exists else None,
                    "can_rollback": deps.can_rollback(base, current_state, it["name"], mode),
                }
                canon = remote.get("canonical_url")
                if canon and canon != it.get("github_url"):
                    try:
                        with deps.state_lock(base):
                            mapping = deps.load_mapping(base)
                            current = mapping.get(it["name"])
                            if isinstance(current, dict) and current.get("url") == it.get("github_url"):
                                current["url"] = canon
                                deps.save_mapping(base, mapping)
                        merged["github_url"] = canon
                        parsed = deps.parse_github_url(canon)
                        if parsed:
                            merged["owner"], merged["repo"] = parsed
                        deps.log(f"RENAME {it['name']}: {it.get('github_url')} -> {canon}")
                    except (OSError, TypeError, ValueError) as exc:
                        deps.log(f"RENAME {it['name']} não persistido: {exc}")
                return merged
            except TimeoutError:
                return {**it, "error": f"Tempo esgotado ({deps.check_timeout:.0f}s) consultando GitHub"}
            except Exception as exc:  # noqa: BLE001 - erro por linha, não derruba tudo
                return {**it, "error": str(exc)}

    gathered = await asyncio.gather(*(_one(it) for it in items), return_exceptions=True)
    out: list[dict] = []
    for it, res in zip(items, gathered):
        if isinstance(res, BaseException):
            out.append({**it, "error": str(res) or type(res).__name__})
        else:
            out.append(res)
    checked_at = datetime.now(UTC).isoformat()
    try:
        with deps.state_lock(base):
            latest_state = deps.load_state(base)
            changed = False
            for item in out:
                if item.get("error"):
                    continue
                entry = latest_state.get(item["name"], {})
                if not isinstance(entry, dict):
                    entry = {}
                entry["last_check"] = checked_at
                latest_state[item["name"]] = entry
                changed = True
            if changed:
                deps.save_state(base, latest_state)
    except (OSError, ValueError) as exc:
        deps.log(f"CHECK estado não persistido: {exc}")
    deps.log(f"CHECK {base} -> {len(out)} repos.")
    return {"path": str(base), "items": out}
