# Migração v1 (Python) → v2 (Rust + GPUI Kit)

Guia das versões 2.0.0/2.1.0 (RepoDeck): o que mudou, como validar a paridade e como voltar para
a v1 se necessário.

## O que muda

- **Desktop nativo** `repodeck` em Rust + GPUI Kit 1.1.0, com telas
  Biblioteca, Atividade e Preferências, atalhos E/C, i18n pt-BR, AccessKit,
  bandeja SNI (Linux/KDE) e instância única.
- **Servidor headless** `repodeck-server` (Axum) mantendo a API HTTP v1
  em `/api/*`, autenticação local/remota, headers de segurança e contrato JSON.
- **Formato em disco compatível**: `repos.json`, `.ghreposync/state.json`,
  `.ghreposync/config.json`, backups `.bak-*` e journals
  `.ghreposync-journal-*.json` são compartilhados entre v1 e v2.
- O código Python/JS da v1.0.1 permanece no repositório congelado como legado
  compatível (branch `release/v1.x`/tag `v1.0.1`) e será removido do `master` após 1–2 releases
  estáveis da v2.

## Validar paridade (dual-run)

O harness sobe o servidor v1 e o servidor Rust em sandboxes separados com o
mesmo fixture compartilhado (`fixtures/dual-run/`) e um mock local da API do
GitHub, sem rede:

```bash
source "$HOME/.cargo/env"
cargo build -p repodeck-server
.venv/bin/python scripts/dual_run/dual_run.py
```

Ele compara, passo a passo (scan, map, backup, check, update, scan, rollback,
scan): status + JSON normalizado, estado em disco, backups e conteúdo
restaurado. No final, cada backend lê o estado final gravado pelo outro
(`cross-read-scan`).

## Empacotamento

- Linux: `packaging/linux/package.sh` → `.tar.gz` (+ `.deb` se `dpkg-deb`).
- macOS: `packaging/macos/package.sh` → `.app` + `.tar.gz` (+ `.dmg`/`.icns`
  no macOS real).
- Windows: `packaging/windows/package.ps1` → `.zip` (+ instalador Inno Setup
  se `iscc`).
- Release: workflow `.github/workflows/release.yml` em tags `v*` gera
  artefatos dos 3 SOs, `SHA256SUMS.txt` e release draft.

## Cutover v2.0.0 — histórico (tag antiga) e RepoDeck 2.1.0

1. Gate local `scripts/cutover_check.sh` verde (fmt, clippy, suíte Rust completa,
   dual-run 9/9 (histórico; atual 10/10 com health-contract), empacotamento Linux/macOS, 201 pytest e 54 testes JS da v1).
2. CI `rust.yml` verde (backend + dual-run + desktop Linux).
3. Release RC `v2.0.0-rc.1` verde nos runners Linux, macOS e Windows
   (`release.yml`), com artefatos e checksums gerados.
4. `Cargo.toml` atualizado para `2.0.0` (histórico; renomeado para `2.1.0` depois), `CHANGELOG.md` e README atualizados.
5. PR #19 revisado e integrado em `master`; tag `v2.0.0` publicada disparando
   o release workflow final (artefatos dos 3 SOs + `SHA256SUMS.txt`).
6. v1 mantida como legado em `v1.0.1`/`release/v1.x` para rollback; remoção do código
   Python/JS do `master` fica para depois de 1–2 releases estáveis da v2.

## Rollback para v1

- O estado em disco é compatível nos dois sentidos: reinstalar a v1.0.1 e
  apontar para a mesma pasta base continua lendo `repos.json` e
  `.ghreposync/state.json` (validado no `cross-read-scan` do dual-run).
- Backups `.bak-*` existentes nunca são apagados na migração inicial.
- Se o desktop falhar, `repodeck-server` Rust pode rodar como daemon
  headless compatível com o contrato v1.