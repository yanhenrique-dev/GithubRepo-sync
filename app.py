"""GithubRepo-sync — FastAPI local. Roda: uvicorn app:app --port 8000."""
from __future__ import annotations

import asyncio
import hmac
import ipaddress
import threading
from collections import deque
from contextlib import asynccontextmanager
from pathlib import Path
from typing import NoReturn
from urllib.parse import urlsplit

from dotenv import load_dotenv
from fastapi import FastAPI, HTTPException, Request
from fastapi.middleware.gzip import GZipMiddleware
from fastapi.responses import FileResponse, JSONResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel, Field

from core import __version__, progress, settings
from core.application.check import check_all
from core.application.deps import AppDeps
from core.application.errors import DomainError, RateLimitedError
from core.application.update import update_artifact
from core.contract import (
    CheckResponse,
    FlagResponse,
    HealthResponse,
    LogResponse,
    OkResponse,
    ProgressResponse,
    RollbackResponse,
    ScanResponse,
    SuggestResponse,
    TokenStatus,
    UpdateResponse,
)
from core.github import (
    fetch_remote,
    invalidate_clients,
    invalidate_remote,
    repo_default_branch,
    suggest_repos,
    token_status,
    validate_branch,
)
from core.locks import prune_registry
from core.scanner import parse_github_url, scan_base
from core.state import (
    load_config,
    load_mapping,
    load_state,
    local_sha_for,
    save_config,
    save_mapping,
    save_state,
    set_local_sha,
    state_lock,
)
from core.updater import (
    _speed_of,
    is_forbidden_base,
    recover_pending,
    rollback_one,
    update_one,
    update_zip_only,
    validate_name,
)

load_dotenv()

LOG: deque[str] = deque(maxlen=300)

CHECK_ONE_TIMEOUT = 60.0  # um repo lento vira erro na linha, não trava o lote
UPDATE_REMOTE_TIMEOUT = 30.0
MAX_CHECK_ITEMS = 1000

# Lock por repo no backend: updates/rollbacks concorrentes do mesmo
# `name` serializam (completa o lock por thread de core/updater).
_async_guard = threading.Lock()
_async_locks: dict[str, asyncio.Lock] = {}
_LOCK_MAX = 256  # bound: sessões longas com muitas pastas não acumulam locks


def _update_lock(name: str) -> asyncio.Lock:
    with _async_guard:
        lk = _async_locks.get(name)
        if lk is None:
            prune_registry(_async_locks, _LOCK_MAX, free=lambda value: not value.locked())
            lk = _async_locks[name] = asyncio.Lock()
        return lk


def _check_name(name: str) -> None:
    try:
        validate_name(name)
    except ValueError as exc:
        raise HTTPException(400, str(exc))


def log(msg: str) -> None:
    line = str(msg).replace("\r", " ").replace("\n", " ")[:1000]
    LOG.append(line)
    # Opcional: teto persistente (GHREPOSYNC_LOG_FILE) — o deque em memória some
    # no restart. Mesma sanitização e limite de tamanho, sem vazar segredos
    # (mensagens vêm de operações locais, token nunca entra).
    log_file = settings.log_file()
    if log_file is not None:
        try:
            log_file.parent.mkdir(parents=True, exist_ok=True)
            from datetime import datetime

            stamp = datetime.now().strftime("%Y-%m-%d %H:%M:%S")
            with log_file.open("a", encoding="utf-8") as fh:
                fh.write(f"{stamp} {line}\n")
        except OSError:
            pass  # log nunca derruba a operação


@asynccontextmanager
async def lifespan(_: FastAPI):
    settings.validate()
    log("GITHUBREPOSYNC PRONTO.")
    yield
    from core.github import close_clients

    await close_clients()


app = FastAPI(title="GithubRepo-sync", version=__version__, lifespan=lifespan)
# M11: /static puro transfere ~100KB de CSS + 47KB de JS sem compressão.
# GZip reduz o cold load para ~15KB sem tocar em rota ou contrato.
app.add_middleware(GZipMiddleware, minimum_size=500)
app.mount("/static", StaticFiles(directory="static"), name="static")


def _host_allowed(request: Request) -> bool:
    if settings.allow_remote():
        return True
    return request.url.hostname in {"127.0.0.1", "localhost", "::1"}


def _is_local_client(host: str | None) -> bool:
    if host == "testclient":
        return True
    if not host:
        return False
    try:
        ip = ipaddress.ip_address(host)
        if isinstance(ip, ipaddress.IPv6Address) and ip.ipv4_mapped is not None:
            ip = ip.ipv4_mapped
        return bool(ip.is_loopback)
    except ValueError:
        return False


def _same_origin(request: Request) -> bool:
    origin = request.headers.get("origin")
    if not origin:
        return True
    try:
        parsed = urlsplit(origin)
    except ValueError:
        return False
    return parsed.scheme in {"http", "https"} and parsed.netloc == request.headers.get("host")


_REMOTE_COOKIE = "repodeck_remote"
_LEGACY_REMOTE_COOKIE = "ghreposync_remote"
_LEGACY_ALLDOWN_COOKIE = "alldown_remote"


def _remote_authorized(request: Request) -> bool:
    """Segredo compartilhado do modo remoto: header Bearer/X-Ghreposync-Token
    ou cookie HttpOnly emitido por POST /api/auth. Comparação em tempo
    constante; sem token configurado, nada é autorizado."""
    expected = settings.remote_token()
    if not expected:
        return False
    auth = request.headers.get("authorization", "")
    provided = auth[7:].strip() if auth.lower().startswith("bearer ") else ""
    if not provided:
        provided = request.headers.get("x-repodeck-token", "").strip()
    if not provided:
        provided = request.headers.get("x-ghreposync-token", "").strip()
    if not provided:
        # Compatibilidade com instalações que já usavam o header antigo.
        provided = request.headers.get("x-alldown-token", "").strip()
    if not provided:
        provided = request.cookies.get(_REMOTE_COOKIE, "")
    if not provided:
        # Sessões emitidas antes da renomeação continuam válidas até expirar.
        provided = request.cookies.get(_LEGACY_REMOTE_COOKIE, "")
    if not provided:
        provided = request.cookies.get(_LEGACY_ALLDOWN_COOKIE, "")
    if not provided:
        return False
    return hmac.compare_digest(provided.encode("utf-8"), expected.encode("utf-8"))


@app.middleware("http")
async def local_only(request: Request, call_next):
    if not _host_allowed(request):
        response = JSONResponse({"detail": "Host não permitido."}, status_code=400)
        response.headers["X-Content-Type-Options"] = "nosniff"
        response.headers["X-Frame-Options"] = "DENY"
        return response
    cross_site = request.headers.get("sec-fetch-site", "").lower() == "cross-site"
    if request.method not in {"GET", "HEAD", "OPTIONS"} and (cross_site or not _same_origin(request)):
        return JSONResponse({"detail": "Origem não permitida."}, status_code=403)
    if settings.allow_remote():
        if (
            request.url.path.startswith("/api/")
            and request.url.path != "/api/auth"
            and not _remote_authorized(request)
        ):
            denied = JSONResponse({"detail": "Autenticacao remota necessaria."}, status_code=401)
            denied.headers["WWW-Authenticate"] = "Bearer"
            denied.headers["X-Content-Type-Options"] = "nosniff"
            denied.headers["X-Frame-Options"] = "DENY"
            return denied
    else:
        client_host = request.client.host if request.client else None
        if not _is_local_client(client_host):
            response = JSONResponse({"detail": "API disponível apenas localmente."}, status_code=403)
            response.headers["X-Content-Type-Options"] = "nosniff"
            response.headers["X-Frame-Options"] = "DENY"
            return response
    response = await call_next(request)
    response.headers["X-Content-Type-Options"] = "nosniff"
    response.headers["X-Frame-Options"] = "DENY"
    response.headers["Referrer-Policy"] = "no-referrer"
    response.headers["Permissions-Policy"] = "geolocation=(), camera=(), microphone=()"
    # M12: blindagem sem unsafe-inline (theme.js é arquivo separado por isso).
    # object-src/base-uri/frame-ancestors fecham injeção de plugin, <base> e
    # embed; form-action trava o <form action="#"> da Biblioteca.
    response.headers["Content-Security-Policy"] = (
        "default-src 'self'; object-src 'none'; base-uri 'none'; "
        "frame-ancestors 'none'; form-action 'self'; "
        "script-src 'self'; style-src 'self'; "
        "img-src 'self' data:; font-src 'self'; connect-src 'self'"
    )
    # Assets versionados (?v=) são imutáveis; o resto do /static revalida em 1h.
    # StaticFiles já trata etag/304 — isto só corta o cold load repetido.
    if request.url.path.startswith("/static/"):
        query = request.url.query or ""
        if "v=" in query:
            response.headers["Cache-Control"] = "public, max-age=31536000, immutable"
        elif "Cache-Control" not in response.headers:
            response.headers["Cache-Control"] = "public, max-age=3600"
    return response


class UpdateBody(BaseModel):
    path: str = Field(min_length=1, max_length=4096)
    name: str = Field(min_length=1, max_length=255)


class MapBody(BaseModel):
    path: str = Field(min_length=1, max_length=4096)
    name: str = Field(min_length=1, max_length=255)
    url: str = Field(min_length=1, max_length=2048)
    branch: str | None = Field(default=None, max_length=255)


class ModeBody(BaseModel):
    path: str = Field(min_length=1, max_length=4096)
    zip_only: bool


class BackupBody(BaseModel):
    path: str = Field(min_length=1, max_length=4096)
    backup: bool


class TokenBody(BaseModel):
    token: str = Field(min_length=1, max_length=255)


def _deps() -> AppDeps:
    """Monta as portas a partir dos globais do módulo, no momento da chamada.

    Manter a leitura aqui (e não no import) preserva os pontos de monkeypatch
    dos testes: `appmod.scan_base`, `fetch_remote`, `update_one`,
    `CHECK_ONE_TIMEOUT` etc. continuam sendo honrados.
    """
    return AppDeps(
        scan_base=scan_base,
        artifact_exists=_artifact_exists,
        parse_github_url=parse_github_url,
        load_mapping=load_mapping,
        save_mapping=save_mapping,
        load_state=load_state,
        save_state=save_state,
        load_config=load_config,
        state_lock=state_lock,
        local_sha_for=local_sha_for,
        set_local_sha=set_local_sha,
        can_rollback=_can_rollback,
        fetch_remote=fetch_remote,
        repo_default_branch=repo_default_branch,
        invalidate_remote=invalidate_remote,
        resolve_with_fallback=_fetch_remote_with_fallback,
        persist_branch=_persist_resolved_branch,
        update_one=update_one,
        update_zip_only=update_zip_only,
        speed_of=_speed_of,
        log=log,
        token=settings.github_token(),
        check_timeout=CHECK_ONE_TIMEOUT,
        max_check_items=MAX_CHECK_ITEMS,
        update_remote_timeout=UPDATE_REMOTE_TIMEOUT,
    )


def _raise_http(exc: Exception) -> NoReturn:
    """Único lugar que traduz erro de domínio para HTTP (a fronteira)."""
    if isinstance(exc, RateLimitedError):
        raise HTTPException(
            429, str(exc), headers={"Retry-After": str(exc.retry_after)}
        ) from exc
    if isinstance(exc, DomainError):
        raise HTTPException(exc.status, str(exc)) from exc
    if isinstance(exc, ValueError):
        raise HTTPException(400, str(exc)) from exc
    raise HTTPException(502, str(exc)) from exc


@app.exception_handler(OSError)
async def _os_error_handler(request: Request, exc: OSError):
    """Disco/permissão: JSON sanitizado, nunca o 500 em texto puro do Starlette."""
    log(f"ERRO de IO: {type(exc).__name__}: {exc}")
    return JSONResponse(
        {"detail": "Erro interno de disco/permissao. Veja o log do servidor."}, status_code=500
    )


@app.exception_handler(Exception)
async def _unhandled_error_handler(request: Request, exc: Exception):
    """Última rede: qualquer erro inesperado vira o mesmo JSON {"detail": ...}."""
    log(f"ERRO interno: {type(exc).__name__}: {exc}")
    return JSONResponse({"detail": "Erro interno do servidor."}, status_code=500)


def resolve_base(path: str) -> Path:
    if not isinstance(path, str) or not path.strip():
        raise HTTPException(400, "Informe o caminho da pasta.")
    try:
        base = Path(path.strip()).expanduser().resolve()
    except (OSError, RuntimeError, ValueError) as exc:
        raise HTTPException(400, f"Caminho inválido: {path!r}") from exc
    if not base.is_dir():
        raise HTTPException(400, f"Pasta não existe: {base}")
    if is_forbidden_base(base):
        raise HTTPException(400, "Pasta de sistema não permitida.")
    return base


def _artifact_exists(item: dict, zip_only: bool) -> bool:
    raw_path = item.get("zip_path") if zip_only else item.get("local_dir")
    if not isinstance(raw_path, str) or not raw_path:
        return False
    try:
        path = Path(raw_path)
        if path.is_symlink():
            return False
        return path.is_file() if zip_only else path.is_dir()
    except OSError:
        return False


def _can_rollback(base: Path, state: dict[str, dict], name: str, zip_only: bool) -> bool:
    entry = state.get(name)
    if not isinstance(entry, dict):
        return False
    keys = ("zip_backup_path", "backup_path") if zip_only else ("dir_backup_path", "backup_path")
    for key in keys:
        raw_path = entry.get(key)
        if not isinstance(raw_path, str) or not raw_path:
            continue
        try:
            path = Path(raw_path)
            if not path.is_absolute():
                path = base / path
            if not path.is_symlink() and path.exists():
                return True
        except OSError:
            continue
    return False


class RemoteAuthBody(BaseModel):
    token: str = Field(min_length=1, max_length=255)


@app.get("/api/auth")
def api_auth_status(request: Request):
    remote = settings.allow_remote()
    return {"remote": remote, "authenticated": _remote_authorized(request) if remote else True}


@app.post("/api/auth")
def api_remote_login(body: RemoteAuthBody, request: Request):
    if not settings.allow_remote():
        raise HTTPException(400, "Modo remoto desligado: login não é necessário.")
    expected = settings.remote_token()
    if not expected or not hmac.compare_digest(body.token.encode("utf-8"), expected.encode("utf-8")):
        raise HTTPException(401, "Token remoto inválido.")
    response = JSONResponse({"ok": True})
    secure = "; Secure" if request.url.scheme == "https" else ""
    response.headers["Set-Cookie"] = (
        f"{_REMOTE_COOKIE}={expected}; HttpOnly; SameSite=Strict; Path=/{secure}"
    )
    return response


@app.get("/")
def index():
    return FileResponse("static/index.html")


@app.get("/api/scan", response_model=ScanResponse)
async def api_scan(path: str):
    b = resolve_base(path)
    try:
        recovered = recover_pending(b, min_age_seconds=30)
    except (OSError, ValueError):
        recovered = []
    if recovered:
        log(f"JOURNAL recuperado no scan: {', '.join(recovered)}")
    try:
        items = await asyncio.to_thread(scan_base, b)
    except ValueError as exc:
        raise HTTPException(400, str(exc))
    with state_lock(b):
        cfg = load_config(b)
        state = load_state(b)
    for it in items:
        st = state.get(it["name"], {})
        selected_exists = _artifact_exists(it, cfg["zip_only"])
        other_exists = _artifact_exists(it, not cfg["zip_only"])
        it["local_sha"] = local_sha_for(
            state, it["name"], cfg["zip_only"], other_exists, selected_exists
        )
        it["can_rollback"] = _can_rollback(b, state, it["name"], cfg["zip_only"])
        it["last_check"] = st.get("last_check") if isinstance(st, dict) else None
    log(f"SCAN {b} -> {len(items)} itens.")
    return {"path": str(b), "items": items, "zip_only": cfg["zip_only"], "backup": cfg["backup"]}


@app.get("/api/check", response_model=CheckResponse)
async def api_check(path: str):
    b = resolve_base(path)
    try:
        return await check_all(b, _deps())
    except (DomainError, ValueError) as exc:
        _raise_http(exc)


@app.post("/api/map", response_model=OkResponse)
def api_map(body: MapBody):
    b = resolve_base(body.path)
    _check_name(body.name)
    if parse_github_url(body.url or "") is None:
        raise HTTPException(400, "URL de GitHub inválida.")
    branch = body.branch.strip() if isinstance(body.branch, str) else None
    if branch:
        try:
            validate_branch(branch)
        except ValueError as exc:
            raise HTTPException(400, str(exc))
    with state_lock(b):
        mapping = load_mapping(b)
        entry: dict[str, object] = {"url": body.url.strip()}
        if branch:
            entry["branch"] = branch
            entry["branch_explicit"] = True
        mapping[body.name] = entry
        save_mapping(b, mapping)
    log(f"MAP {body.name} -> {body.url.strip()}")
    return {"ok": True}


def _set_config_flag(path: str, key: str, value: bool, label: str) -> dict:
    b = resolve_base(path)
    with state_lock(b):
        cfg = load_config(b)
        cfg[key] = value
        save_config(b, cfg)
    log(f"{label} {b} -> {value}")
    return {"ok": True, key: value}


@app.post("/api/mode", response_model=FlagResponse)
def api_mode(body: ModeBody):
    return _set_config_flag(body.path, "zip_only", body.zip_only, "MODE")


@app.post("/api/backup", response_model=FlagResponse)
def api_backup(body: BackupBody):
    return _set_config_flag(body.path, "backup", body.backup, "BACKUP")


async def _fetch_remote_with_fallback(item: dict, timeout: float) -> tuple[dict, str]:
    loop = asyncio.get_running_loop()
    deadline = loop.time() + timeout

    async def remaining() -> float:
        value = deadline - loop.time()
        if value <= 0:
            raise TimeoutError
        return value

    branch = item["branch"]
    try:
        remote = await asyncio.wait_for(
            fetch_remote(item["owner"], item["repo"], branch), await remaining()
        )
    except ValueError:
        if item.get("branch_explicit"):
            raise
        resolved = await asyncio.wait_for(
            repo_default_branch(item["owner"], item["repo"]), await remaining()
        )
        if not resolved or resolved == branch:
            raise
        branch = resolved
        remote = await asyncio.wait_for(
            fetch_remote(item["owner"], item["repo"], branch), await remaining()
        )
    return remote, branch


def _persist_resolved_branch(base: Path, item: dict, branch: str) -> None:
    if item.get("branch_explicit") or branch == item.get("branch"):
        return
    try:
        with state_lock(base):
            mapping = load_mapping(base)
            current = mapping.get(item["name"])
            if not isinstance(current, dict):
                return
            if item.get("github_url") and current.get("url") != item.get("github_url"):
                return
            if current.get("branch_explicit") is True:
                return
            current_branch = current.get("branch")
            if current_branch and current_branch != item.get("branch"):
                return
            current["branch"] = branch
            current["branch_explicit"] = False
            save_mapping(base, mapping)
    except (OSError, ValueError) as exc:
        log(f"BRANCH {item['name']} não persistida: {exc}")


@app.post("/api/update", response_model=UpdateResponse)
async def api_update(body: UpdateBody):
    b = resolve_base(body.path)
    _check_name(body.name)
    async with _update_lock(body.name):
        try:
            return await update_artifact(b, body.name, _deps())
        except (DomainError, ValueError) as exc:
            _raise_http(exc)


@app.post("/api/rollback", response_model=RollbackResponse)
async def api_rollback(body: UpdateBody):
    b = resolve_base(body.path)
    _check_name(body.name)
    async with _update_lock(body.name):
        try:
            res = await asyncio.to_thread(rollback_one, b, body.name, load_config(b)["zip_only"])
        except Exception as exc:  # noqa: BLE001
            raise HTTPException(400, str(exc))
        log(f"ROLLBACK {body.name} <- {res['restored_from']}")
        return {"ok": True, **res}


@app.get("/api/health", response_model=HealthResponse)
def api_health():
    return {"ok": True, "service": "GithubRepo-sync", "version": __version__}


@app.get("/api/log", response_model=LogResponse)
def api_log():
    return {"lines": list(LOG)}


@app.get("/api/progress", response_model=ProgressResponse)
def api_progress():
    return progress.current()


@app.get("/api/token", response_model=TokenStatus)
async def api_token():
    return await token_status()


@app.post("/api/token", response_model=OkResponse)
async def api_set_token(body: TokenBody):
    """Salva o token na máquina local. O valor nunca volta na resposta nem no log."""
    try:
        settings.set_github_token(body.token)
    except ValueError as exc:
        raise HTTPException(400, str(exc))
    await invalidate_clients()
    log("TOKEN salvo localmente em .env.")
    return {"ok": True}


@app.delete("/api/token", response_model=OkResponse)
async def api_delete_token():
    """Remove o token salvo e volta ao modo sem autenticação."""
    settings.clear_github_token()
    await invalidate_clients()
    log("TOKEN removido do .env local.")
    return {"ok": True}


@app.get("/api/suggest", response_model=SuggestResponse)
async def api_suggest(q: str):
    try:
        items = await suggest_repos(q)
    except (DomainError, ValueError) as exc:
        _raise_http(exc)
    except RuntimeError as exc:
        raise HTTPException(400, str(exc))
    except Exception as exc:  # noqa: BLE001
        raise HTTPException(502, f"Falha ao sugerir: {exc}")
    return {"items": items}
