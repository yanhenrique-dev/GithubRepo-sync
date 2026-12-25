#!/usr/bin/env python3
"""Harness de dual-run Python v1 x Rust v2 com fixtures compartilhadas.

Executa o mesmo fluxo HTTP nos dois backends — scan, map, flag de backup,
check, update, scan, rollback, scan — e compara, a cada passo:

  * o JSON da resposta (status + corpo normalizado);
  * o estado em disco (`repos.json`, `.ghreposync/state.json`, `config.json`
    e `.bak`);
  * os backups gerados e o conteúdo restaurado pelo rollback.

O mock da API do GitHub fica em processo; o download do ZIP é servido pelo
fixture compartilhado (`fixtures/dual-run/`) sem tocar na rede. O código v1
não é alterado: `run_python_server.py` apenas injeta o mock em memória.

Uso:
    cargo build -p repodeck-server
    .venv/bin/python scripts/dual_run/dual_run.py

Variáveis:
    REPODECK_RUST_SERVER   caminho do binário repodeck-server
    REPODECK_PYTHON        interpretador com dependências da v1 (fastapi/uvicorn)
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "fixtures" / "dual-run"
REMOTE_SHA = "a" * 40
REMOTE_MESSAGE = "feat: widget v2"
REMOTE_DATE = "2026-01-02T03:04:05Z"

BAK_RE = re.compile(r"\.bak-\d{8}-\d{6}-\d{6}-[0-9a-f]{8}")
STAMP_RE = re.compile(r"\d{8}-\d{6}-\d{6}-[0-9a-f]{8}")
ISO_RE = re.compile(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2})")


class MockGitHubHandler(BaseHTTPRequestHandler):
    def log_message(self, format, *args):  # noqa: ANN001, A002, ARG002
        return

    def do_GET(self):  # noqa: N802
        path = urllib.parse.urlsplit(self.path).path
        if path == "/repos/acme/widget/commits/main":
            self._json(
                {
                    "sha": REMOTE_SHA,
                    "commit": {
                        "author": {"date": REMOTE_DATE},
                        "message": REMOTE_MESSAGE,
                    },
                }
            )
        elif path == "/repos/acme/widget":
            self._json(
                {
                    "full_name": "acme/widget",
                    "html_url": "https://github.com/acme/widget",
                    "stargazers_count": 42,
                    "description": "fixture dual-run",
                    "default_branch": "main",
                }
            )
        elif path == "/rate_limit":
            self._json({"resources": {"core": {"remaining": 4999, "limit": 5000}}})
        elif path == "/search/repositories":
            self._json({"items": []})
        else:
            self._json({"message": "Not Found"}, status=404)

    def _json(self, payload, status=200):  # noqa: ANN001
        raw = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def build_fixture_zip(dest: Path) -> Path:
    update_root = FIXTURES / "update"
    with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for file in sorted(update_root.rglob("*")):
            if not file.is_file():
                continue
            arcname = "acme-widget-" + REMOTE_SHA + "/" + file.relative_to(update_root).as_posix()
            info = zipfile.ZipInfo(arcname, date_time=(2020, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            archive.writestr(info, file.read_bytes())
    return dest


def clean_env(sandbox: Path) -> dict[str, str]:
    home = sandbox / "home"
    tmp = sandbox / "tmp"
    home.mkdir(parents=True, exist_ok=True)
    tmp.mkdir(parents=True, exist_ok=True)
    return {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": str(home),
        "TMPDIR": str(tmp),
        "XDG_RUNTIME_DIR": str(tmp),
        "LANG": "C.UTF-8",
        "LC_ALL": "C.UTF-8",
        "GITHUB_TOKEN": "",
        "REPODECK_ALLOW_REMOTE": "0",
        "GHREPOSYNC_ALLOW_REMOTE": "0",
    }


def http_call(
    base_url: str,
    method: str,
    path: str,
    *,
    params: dict | None = None,
    body: dict | None = None,
    timeout: float = 30.0,
) -> tuple[int, object]:
    url = base_url + path
    if params:
        url += "?" + urllib.parse.urlencode(params)
    data = None
    headers = {"Accept": "application/json"}
    if body is not None:
        data = json.dumps(body).encode("utf-8")
        headers["Content-Type"] = "application/json"
    request = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            raw = response.read().decode("utf-8")
            status = response.status
    except urllib.error.HTTPError as exc:
        raw = exc.read().decode("utf-8", errors="replace")
        status = exc.code
    try:
        parsed = json.loads(raw) if raw else None
    except json.JSONDecodeError:
        parsed = raw
    return status, parsed


def wait_ready(base_url: str, proc: subprocess.Popen, log_path: Path) -> None:
    deadline = time.monotonic() + 20.0
    last_error = ""
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            log = log_path.read_text(errors="replace") if log_path.exists() else ""
            raise RuntimeError(
                f"servidor encerrou antes de ficar pronto (exit {proc.returncode}):\n{log}"
            )
        try:
            status, _ = http_call(base_url, "GET", "/api/health", timeout=1.0)
            if status == 200:
                return
            last_error = f"HTTP {status}"
        except Exception as exc:  # noqa: BLE001
            last_error = str(exc)
        time.sleep(0.1)
    log = log_path.read_text(errors="replace") if log_path.exists() else ""
    raise RuntimeError(f"timeout aguardando {base_url}: {last_error}\n{log}")


def normalize_text(text: str, base: Path) -> str:
    text = text.replace(str(base), "<BASE>")
    text = BAK_RE.sub(".bak-<STAMP>", text)
    text = STAMP_RE.sub("<STAMP>", text)
    text = ISO_RE.sub("<ISO>", text)
    return text


def normalize_value(value, base: Path):  # noqa: ANN001
    if isinstance(value, str):
        return normalize_text(value, base)
    if isinstance(value, list):
        return [normalize_value(item, base) for item in value]
    if isinstance(value, dict):
        return {key: normalize_value(item, base) for key, item in value.items()}
    return value


def snapshot_base(base: Path) -> dict[str, object]:
    out: dict[str, object] = {}
    for path in sorted(base.rglob("*")):
        rel = path.relative_to(base).as_posix()
        rel = BAK_RE.sub(".bak-<STAMP>", rel)
        rel = STAMP_RE.sub("<STAMP>", rel)
        if path.is_symlink():
            out[rel] = {"type": "symlink", "target": os.readlink(path)}
        elif path.is_dir():
            out[rel + "/"] = {"type": "dir"}
        else:
            data = path.read_bytes()
            if rel.endswith(".json") or rel.endswith(".json.bak"):
                try:
                    parsed = json.loads(data.decode("utf-8"))
                except (UnicodeDecodeError, json.JSONDecodeError):
                    out[rel] = {"type": "bytes", "sha256": hashlib.sha256(data).hexdigest()}
                else:
                    out[rel] = {"type": "json", "value": normalize_value(parsed, base)}
            else:
                try:
                    text = data.decode("utf-8")
                except UnicodeDecodeError:
                    out[rel] = {"type": "bytes", "sha256": hashlib.sha256(data).hexdigest()}
                else:
                    out[rel] = {"type": "file", "text": normalize_text(text, base)}
    return out


def diff_report(label: str, left, right) -> str:  # noqa: ANN001
    left_text = json.dumps(left, indent=2, sort_keys=True, ensure_ascii=False)
    right_text = json.dumps(right, indent=2, sort_keys=True, ensure_ascii=False)
    import difflib

    lines = list(
        difflib.unified_diff(
            left_text.splitlines(),
            right_text.splitlines(),
            fromfile=f"python/{label}",
            tofile=f"rust/{label}",
            lineterm="",
        )
    )
    return "\n".join(lines[:120])


def main() -> int:
    parser = argparse.ArgumentParser(description="Dual-run Python v1 x Rust v2")
    parser.add_argument(
        "--rust-server",
        default=os.environ.get(
            "REPODECK_RUST_SERVER", str(ROOT / "target" / "debug" / "repodeck-server")
        ),
    )
    parser.add_argument("--python", default=os.environ.get("REPODECK_PYTHON"))
    parser.add_argument("--keep", action="store_true", help="não apaga o sandbox temporário")
    parser.add_argument("--report", help="grava o relatório JSON neste caminho")
    args = parser.parse_args()

    rust_server = Path(args.rust_server).expanduser().resolve()
    if not rust_server.is_file():
        print(
            f"Binário Rust não encontrado: {rust_server}. "
            "Rode: cargo build -p repodeck-server",
            file=sys.stderr,
        )
        return 2
    python_bin = args.python
    if python_bin:
        candidate = Path(python_bin).expanduser()
        if candidate.exists():
            python_bin = str(candidate.resolve())
        else:
            python_bin = shutil.which(python_bin) or python_bin
    else:
        venv_python = ROOT / ".venv" / "bin" / "python"
        python_bin = str(venv_python) if venv_python.exists() else sys.executable

    work = Path(tempfile.mkdtemp(prefix="repodeck-dual-run-"))
    servers: list[tuple[str, subprocess.Popen, Path]] = []
    mock = None
    report: list[dict] = []
    failures: list[str] = []
    try:
        fixture_zip = build_fixture_zip(work / "fixture-update.zip")
        zip_bytes = fixture_zip.stat().st_size
        update_bytes = sum(
            file.stat().st_size for file in (FIXTURES / "update").rglob("*") if file.is_file()
        )
        old_bytes = sum(
            file.stat().st_size
            for file in (FIXTURES / "base" / "my-widget").rglob("*")
            if file.is_file()
        )

        py_sandbox = work / "python"
        rs_sandbox = work / "rust"
        py_base = py_sandbox / "base"
        rs_base = rs_sandbox / "base"
        shutil.copytree(FIXTURES / "base", py_base)
        shutil.copytree(FIXTURES / "base", rs_base)

        mock = ThreadingHTTPServer(("127.0.0.1", 0), MockGitHubHandler)
        mock_port = mock.server_address[1]
        threading.Thread(target=mock.serve_forever, daemon=True).start()
        api_base = f"http://127.0.0.1:{mock_port}"

        rust_port = free_port()
        rust_env = clean_env(rs_sandbox)
        rust_env["RUST_LOG"] = "warn"
        rust_env["REPODECK_GITHUB_API_BASE"] = api_base
        rust_env["REPODECK_TEST_DOWNLOAD_FILE"] = str(fixture_zip)
        rust_log = rs_sandbox / "server.log"
        rust_handle = rust_log.open("w")
        rust_proc = subprocess.Popen(
            [
                str(rust_server),
                "--env-file",
                str(rs_sandbox / "server.env"),
                "--host",
                "127.0.0.1",
                "--port",
                str(rust_port),
            ],
            cwd=rs_sandbox,
            env=rust_env,
            stdout=rust_handle,
            stderr=subprocess.STDOUT,
        )
        servers.append(("rust", rust_proc, rust_log))

        py_port = free_port()
        py_work = py_sandbox / "work"
        py_work.mkdir(parents=True, exist_ok=True)
        (py_work / "static").symlink_to(ROOT / "static", target_is_directory=True)
        (py_work / ".env").write_text("", encoding="utf-8")
        py_env = clean_env(py_sandbox)
        py_env.update(
            {
                "REPODECK_DUAL_WORKDIR": str(py_work),
                "REPODECK_DUAL_DOWNLOAD_FILE": str(fixture_zip),
                "REPODECK_DUAL_API_BASE": api_base,
                "REPODECK_DUAL_PORT": str(py_port),
                "PYTHONPATH": str(ROOT),
            }
        )
        py_log = py_sandbox / "server.log"
        py_handle = py_log.open("w")
        py_proc = subprocess.Popen(
            [python_bin, str(ROOT / "scripts" / "dual_run" / "run_python_server.py")],
            cwd=py_work,
            env=py_env,
            stdout=py_handle,
            stderr=subprocess.STDOUT,
        )
        servers.append(("python", py_proc, py_log))

        py_url = f"http://127.0.0.1:{py_port}"
        rs_url = f"http://127.0.0.1:{rust_port}"
        wait_ready(py_url, py_proc, py_log)
        wait_ready(rs_url, rust_proc, rust_log)
        print(f"[dual-run] mock GitHub {api_base} | Python v1 {py_url} | Rust v2 {rs_url}")

        # Contrato /api/health: v1 legado mantém o nome de serviço antigo e a
        # própria versão; comparamos a estrutura/ok e normalizamos serviço/versão.
        health = {}
        for side, url in (("python", py_url), ("rust", rs_url)):
            status, body = http_call(url, "GET", "/api/health")
            ok_body = isinstance(body, dict)
            health[side] = {
                "status": status,
                "ok": ok_body and body.get("ok") is True,
                "service_ok": ok_body
                and body.get("service") in {"RepoDeck", "GithubRepo-sync"},
                "version_ok": ok_body and isinstance(body.get("version"), str) and bool(body.get("version")),
            }
        health_ok = health["python"] == health["rust"] and health["rust"]["status"] == 200 and health["rust"]["ok"]
        report.append({"step": "health-contract", "ok": health_ok, "python": health["python"], "rust": health["rust"]})
        if health_ok:
            print("[ok] health-contract: ok=true, service/version presentes (marca/versão normalizadas)")
        else:
            failures.append("health-contract: contrato divergente")
            print(f"[FAIL] health-contract: {health}")

        steps = [
            ("scan-inicial", "GET", "/api/scan", None, {"path": "{{BASE}}"}),
            (
                "map",
                "POST",
                "/api/map",
                {
                    "path": "{{BASE}}",
                    "name": "my-widget",
                    "url": "https://github.com/acme/widget",
                },
                None,
            ),
            (
                "backup-on",
                "POST",
                "/api/backup",
                {"path": "{{BASE}}", "backup": True},
                None,
            ),
            ("check", "GET", "/api/check", None, {"path": "{{BASE}}"}),
            (
                "update",
                "POST",
                "/api/update",
                {"path": "{{BASE}}", "name": "my-widget"},
                None,
            ),
            ("scan-pos-update", "GET", "/api/scan", None, {"path": "{{BASE}}"}),
            (
                "rollback",
                "POST",
                "/api/rollback",
                {"path": "{{BASE}}", "name": "my-widget"},
                None,
            ),
            ("scan-pos-rollback", "GET", "/api/scan", None, {"path": "{{BASE}}"}),
        ]

        for label, method, path, body, params in steps:
            results = {}
            snapshots = {}
            for side, url, base_path in (
                ("python", py_url, py_base),
                ("rust", rs_url, rs_base),
            ):
                def fill(value):  # noqa: ANN001
                    if isinstance(value, str):
                        return value.replace("{{BASE}}", str(base_path))
                    if isinstance(value, dict):
                        return {k: fill(v) for k, v in value.items()}
                    return value

                status, payload = http_call(
                    url, method, path, params=fill(params), body=fill(body)
                )
                results[side] = {
                    "status": status,
                    "body": normalize_value(payload, base_path),
                }
                snapshots[side] = snapshot_base(base_path)
            step_ok = True
            if results["python"] != results["rust"]:
                step_ok = False
                failures.append(f"{label}: JSON divergente")
                print(f"[FAIL] {label}: JSON divergente")
                print(diff_report(f"{label}-json", results["python"], results["rust"]))
            if snapshots["python"] != snapshots["rust"]:
                step_ok = False
                failures.append(f"{label}: estado em disco divergente")
                print(f"[FAIL] {label}: estado em disco divergente")
                print(
                    diff_report(
                        f"{label}-disco", snapshots["python"], snapshots["rust"]
                    )
                )
            report.append(
                {
                    "step": label,
                    "ok": step_ok,
                    "python": results["python"],
                    "rust": results["rust"],
                    "disk_python": snapshots["python"],
                    "disk_rust": snapshots["rust"],
                }
            )
            if step_ok:
                print(
                    f"[ok] {label}: JSON igual, disco igual "
                    f"({len(snapshots['python'])} entradas)"
                )

            if label == "update" and step_ok:
                for side, base_path, result in (
                    ("python", py_base, results["python"]["body"]),
                    ("rust", rs_base, results["rust"]["body"]),
                ):
                    body_norm = result
                    expected_backup = f"<BASE>/my-widget.bak-<STAMP>"
                    checks = {
                        "status": results[side]["status"] == 200,
                        "ok": body_norm.get("ok") is True,
                        "remote_sha": body_norm.get("remote_sha") == REMOTE_SHA,
                        "zip_only": body_norm.get("zip_only") is False,
                        "backup": body_norm.get("backup") == expected_backup,
                        "old_bytes": body_norm.get("old_bytes") == old_bytes,
                        "new_bytes": body_norm.get("new_bytes") == update_bytes,
                        "download_bytes": body_norm.get("download_bytes") == zip_bytes,
                        "speed_bps": body_norm.get("speed_bps") == round(float(zip_bytes), 1),
                    }
                    bad = [name for name, ok in checks.items() if not ok]
                    if bad:
                        failures.append(f"update/{side}: expectativas falharam: {bad}")
                        print(f"[FAIL] update/{side}: expectativas falharam: {bad}")
                    snap = snapshots[side]
                    if snap.get("my-widget.bak-<STAMP>/") is None:
                        failures.append(f"update/{side}: backup ausente")
                    if snap.get("my-widget/README.md", {}).get("text") != "widget v2\n":
                        failures.append(f"update/{side}: README não atualizado")
                    if snap.get("my-widget/src/lib.txt", {}).get("text") != "novo conteudo\n":
                        failures.append(f"update/{side}: arquivo novo ausente")
                    state = (
                        snap.get(".ghreposync/state.json", {}).get("value", {}).get("my-widget", {})
                    )
                    if state.get("local_sha") != REMOTE_SHA or state.get("dir_sha") != REMOTE_SHA:
                        failures.append(f"update/{side}: state sem local_sha/dir_sha")
                    if not str(state.get("backup_path", "")).startswith("<BASE>/my-widget.bak-"):
                        failures.append(f"update/{side}: state backup_path inválido")

            if label == "rollback" and step_ok:
                for side, snap, result in (
                    ("python", snapshots["python"], results["python"]),
                    ("rust", snapshots["rust"], results["rust"]),
                ):
                    body_norm = result["body"]
                    checks = {
                        "status": result["status"] == 200,
                        "ok": body_norm.get("ok") is True,
                        "name": body_norm.get("name") == "my-widget",
                        "restored_from": body_norm.get("restored_from")
                        == "<BASE>/my-widget.bak-<STAMP>",
                        "zip_only": body_norm.get("zip_only") is False,
                    }
                    bad = [name for name, ok in checks.items() if not ok]
                    if bad:
                        failures.append(f"rollback/{side}: expectativas falharam: {bad}")
                        print(f"[FAIL] rollback/{side}: expectativas falharam: {bad}")
                    if snap.get("my-widget/README.md", {}).get("text") != "widget v1\n":
                        failures.append(f"rollback/{side}: README não restaurado")
                    if "my-widget/src/lib.txt" in snap:
                        failures.append(f"rollback/{side}: arquivo novo sobrou")
                    if "my-widget.bak-<STAMP>/" in snap:
                        failures.append(f"rollback/{side}: backup não foi removido")
                    state = (
                        snap.get(".ghreposync/state.json", {}).get("value", {}).get("my-widget", {})
                    )
                    if "local_sha" in state or "dir_sha" in state:
                        failures.append(f"rollback/{side}: state ainda tem SHA")
                    if "backup_path" in state or "dir_backup_path" in state:
                        failures.append(f"rollback/{side}: state ainda tem backup")
                    if "rolled_back_at" not in state:
                        failures.append(f"rollback/{side}: state sem rolled_back_at")

        # Compatibilidade bidirecional de estado: cada backend lê o estado
        # final gravado pelo outro e o scan tem de bater.
        cross_py_base = work / "cross" / "rust-le-python" / "base"
        cross_rs_base = work / "cross" / "python-le-rust" / "base"
        shutil.copytree(py_base, cross_py_base)
        shutil.copytree(rs_base, cross_rs_base)
        py_cross_status, py_cross_body = http_call(
            py_url, "GET", "/api/scan", params={"path": str(cross_rs_base)}
        )
        rs_cross_status, rs_cross_body = http_call(
            rs_url, "GET", "/api/scan", params={"path": str(cross_py_base)}
        )
        cross_py = {
            "status": py_cross_status,
            "body": normalize_value(py_cross_body, cross_rs_base),
        }
        cross_rs = {
            "status": rs_cross_status,
            "body": normalize_value(rs_cross_body, cross_py_base),
        }
        cross_snaps = {
            "python": snapshot_base(cross_rs_base),
            "rust": snapshot_base(cross_py_base),
        }
        cross_ok = cross_py == cross_rs and cross_snaps["python"] == cross_snaps["rust"]
        report.append(
            {
                "step": "cross-read-scan",
                "ok": cross_ok,
                "python": cross_py,
                "rust": cross_rs,
                "disk_python": cross_snaps["python"],
                "disk_rust": cross_snaps["rust"],
            }
        )
        if cross_ok:
            print("[ok] cross-read-scan: Python lê estado Rust e Rust lê estado Python")
        else:
            failures.append("cross-read-scan: estado cruzado divergente")
            print("[FAIL] cross-read-scan: estado cruzado divergente")
            if cross_py != cross_rs:
                print(diff_report("cross-read-json", cross_py, cross_rs))
            if cross_snaps["python"] != cross_snaps["rust"]:
                print(
                    diff_report(
                        "cross-read-disco", cross_snaps["python"], cross_snaps["rust"]
                    )
                )

        if args.report:
            Path(args.report).write_text(
                json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
            )
        if failures:
            print(f"[dual-run] FALHOU: {len(failures)} divergência(s):")
            for failure in failures:
                print(f"  - {failure}")
            for name, proc, log_path in servers:
                if log_path.exists():
                    tail = log_path.read_text(errors="replace").strip().splitlines()[-20:]
                    if tail:
                        print(f"--- log {name} ---")
                        print("\n".join(tail))
            return 1
        print(
            f"[dual-run] OK: {len(steps) + 2} passos com paridade total Python v1 x Rust v2"
        )
        return 0
    finally:
        for _name, proc, _log in servers:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=5)
        if mock is not None:
            mock.shutdown()
            mock.server_close()
        if args.keep:
            print(f"[dual-run] sandbox preservado em {work}")
        else:
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
