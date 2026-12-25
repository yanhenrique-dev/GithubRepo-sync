# Matriz de paridade — v1 Python × v2 Rust

Este arquivo é a fonte viva do que já foi migrado para Rust (branch
`rewrite/rust-gpui`) e do que ainda falta. A referência completa do
comportamento v1 está em [REWRITE-RUST-GPUI.md](REWRITE-RUST-GPUI.md) e no
código Python em `master`.

Legenda: ✅ implementado e coberto por teste Rust · 🟡 parcial · ⬜ pendente.

## Backend / domínio

| Área | v1 fonte | Rust | Status |
|---|---|---|---|
| Validação de URL GitHub, owner/repo, branch, nome local, backups | `core/scanner.py`, `core/github.py`, `core/updater.py` | `repodeck-domain::validation` | ✅ |
| Modelos e JSON do contrato (scan/check/update/rollback/token/etc.) | `core/contract.py` | `repodeck-domain::models` | ✅ (snapshots equivalentes; OpenAPI Rust ainda não gerado) |
| Erros de domínio + status HTTP/Retry-After | `core/application/errors.py` | `repodeck-domain::errors` | ✅ |
| Settings/.env (`REPODECK_*` + legado `GHREPOSYNC_*`/`ALLDOWN_*`, token atômico, validate) | `core/settings.py` | `repodeck-adapters::settings` | ✅ |
| State store atômico, .bak, quarentena/restauração, migração .alldown | `core/state.py` | `repodeck-adapters::state` | ✅ |
| Metadados dentro de ZIP/pasta (package.json, pyproject, README… ) | `core/zipmeta.py` | `repodeck-adapters::zipmeta` | ✅ |
| Scanner (pastas/zips, owner__repo, mapping, backups ignorados) | `core/scanner.py` | `repodeck-adapters::scanner` | ✅ |
| GitHub client (fetch, cache, branch default, rename, suggest, quota, 401/429) | `core/github.py` | `repodeck-adapters::github` | ✅ |
| Download seguro (https/hosts/IP/DNS/redirect/limites/progresso) | `core/updater.py` | `repodeck-adapters::updater` | ✅ |
| Extração ZIP segura (Zip-Slip/limites/symlinks) | `core/updater.py` | `repodeck-adapters::updater` | ✅ |
| Swap atômico, journal fsync, recuperação, backup/retenção, rollback, modo zip | `core/updater.py` | `repodeck-adapters::updater` | ✅ |
| Progresso/Log bus + casos de uso (scan/check/map/update/rollback/token) | `core/application/*`, `app.py` | `repodeck-application` | ✅ |
| API HTTP v1, auth local/remota, cookie/headers legados, CSP/headers | `app.py` | `repodeck-server` | ✅ |
| Binário `repodeck-server` (CLI/env/`.env`) | `app.py` + uvicorn | `repodeck-server/src/main.rs` | ✅ |
| Dual-run Python v1 × Rust v2 (JSON, disco, backups, rollback, leitura cruzada, health normalizado) | harness `scripts/dual_run/dual_run.py` | 10 passos (health normaliza service/version pela marca/versão legada) | ✅ |

## Testes

| Suíte | v1 | Rust atual |
|---|---|---|
| Testes de domínio/validação/modelos | Python | 7 ✅ |
| Testes de settings/state/locks/zipmeta/scanner/github/updater | Python | 31 ✅ |
| Testes de progresso/aplicação (inclui broadcast de fim/fase) | Python | 2 ✅ |
| Testes de API HTTP/auth/contrato/CSRF/JSON | Python | 8 ✅ |
| Testes de view-model/i18n/prefs/shortcuts/token/batch + titlebar headless do desktop | JS | 13 ✅ |
| Testes de bandeja SNI e instância única | — | 4 ✅ |
| Total | 201 Python + 54 JS | **65 Rust** |

## Frontend GPUI Kit 1.1.0

| Área | Status |
|---|---|
| Workspace member `repodeck-desktop` + `gpui-kit = "=1.1.0"` | ✅ |
| Backend local em processo (`FsSettings`/`FsStateStore`/`FsDiscovery`/`ReqwestGitHubClient`/`FsArtifactUpdater`) | ✅ |
| Barra personalizada (titlebar) | ✅ `TitleBar` do GPUI Kit com `WindowDecorations::Client`, altura 48px, paleta v1, marca SVG `#i-mark` e “Aparência” na navegação; opções de janela cobertas por teste headless |
| Barra de rolagem personalizada | ✅ páginas usam `.overflow_y_scrollbar()` (overlay do GPUI Kit) com trilho transparente e thumb nas cores da paleta v1 |
| Alinhamento visual v1 (`docs/STYLEGUIDE.md`) | ✅ paleta escura/clara aplicada ao tema GPUI Kit, topbar 48px com marca/ícones, conexão GitHub e sync-state, páginas em largura total com padding de 16px nas bordas (sem margens laterais de 1280px), cards raio 8px, stat cards clicáveis (4), status-line tonal, `LiveRegion` oculto para anúncios |
| Shell: topbar, navegação Biblioteca/Atividade/Preferências/Adicionar pasta, tema com ícone Sol/Lua | ✅ |
| Preferências: switches Auto/Só-ZIP/Backup/Atalhos com descrições e tags de estado, card GitHub com token mascarado salvar/remover, status/cota, nota de segurança | ✅ |
| Biblioteca: card Pasta em serviço (ícone/captions), auto-scan inicial com pasta salva, Escanear (scan + check automático + Enter no caminho), status-line tonal com ícone do tom e progresso, 4 stat cards (filtros), Checar agora, Atualizar pendentes (lote), tag "sem backup", Atualizar/Reverter com confirmação; linhas/check atualizados após update e rollback | ✅ |
| Tabela virtualizada | ✅ `DataTable` com 7 colunas da v1 (Repositório, Branch, Artefato, Local, Remoto, Estado, Ações), avatar/iniciais, ações por linha com ícones (checar/atualizar/reverter), labels de acessibilidade |
| Filtros + busca | ✅ Todos/Atualizar/Em dia segmentados + busca com ícone por nome/dono/repo (InputEvent → view-model puro), compartilhada com a fila |
| Fila "Para revisar" | ✅ itens sem dono/erro acima da coleção (sem duplicar na tabela), avatar, artefato, dica (erro/tentativas/sugestão), "Checar de novo" e mapeamento inline |
| Atualizar pendentes em lote | ✅ `pending_update_names` (lista visível, mapeados e `behind`), atualiza em sequência + rescan/check final, notificação de sucesso/parcial |
| Detecção automática ao colar caminho | ✅ `looks_like_path` + debounce 900ms no input de pasta quando Auto está ligado; caminho inválido vira status warning; toggle Auto ligado dispara scan imediato; Enter no input também escaneia |
| Mapeamento inline + sugestões | ✅ URL/branch, sugestões da Search API clicáveis (protegidas contra resposta atrasada de outro item), salvar com rescan/check |
| Progresso/toasts em tempo real | ✅ `ProgressBus::subscribe` via bridge Tokio→GPUI; `Progress` determinado/indeterminado + notificação de done/error |
| Atividade: log virtualizado + polling só na view ativa | ✅ página com header/descrição, card Log da operação, refresh icon-only, `v_virtual_list` + `LogBus`; polling 8s só enquanto `AppView::Activity` está ativa (cancelado ao sair) |
| Atalhos globais E/C com opt-out | ✅ `KeyBinding` em contexto `GhWorkspace && !Input` (não dispara em campos de texto), switch "Atalhos de teclado" + `shortcut_allowed` testado |
| i18n pt-BR | ✅ `rust-i18n` 4.2 + `locales/ui.yml` (pt-BR/en), `extend!(gpui_component)` e `set_locale("pt-BR")` |
| Acessibilidade AccessKit | ✅ `accessibility_id`/`accessibility_label` em botões, inputs, switches e DataTable; `LiveRegion` para o status; `cell_label` na tabela |
| Preferências em XDG | ✅ `XDG_CONFIG_HOME/repodeck/ui.json` (dark, auto_scan, shortcuts, base_path, filter) com escrita atômica + fsync, fallback `githubreposync/ui.json`, XDG absoluto e fallback HOME/temp testados |
| Bandeja/SNI | ✅ `ksni` (StatusNotifierItem/KDE Plasma) com menu Abrir janela/Sair; fallback silencioso sem watcher/D-Bus |
| Instância única | ✅ lock exclusivo `fs2` em diretório privado 0700 (`$XDG_RUNTIME_DIR/repodeck/instance.lock`, `~/.cache/repodeck/instance.lock` ou temp), `O_NOFOLLOW` no Unix e erro de I/O distinguido de instância ativa + testes |
| Empacotamento Linux | ✅ `package.sh` gera `.tar.gz` (desktop + servidor + desktop entry/ícone/licença) e `.deb`; validado no runner `ubuntu-24.04` |
| Empacotamento macOS | ✅ `package.sh` gera `.app` + `.tar.gz` + DMG/`.icns`; validado no runner `macos-latest` |
| Empacotamento Windows | ✅ `package.ps1` + `repodeck.iss` geram ZIP portátil e instalador Inno Setup; validado no runner `windows-latest` |
| Release CI (3 SOs, checksums, GitHub Release) | ✅ `.github/workflows/release.yml` validado na tag `v2.0.0-rc.1` nos 3 SOs (histórico); agora com preflight tag × `Cargo.toml`, testes backend + dual-run, actions fixadas por SHA e Inno Setup 6.7.1 |
| Cutover v2.0.0 (`master`, versão 2.0.0, tag e release) | ✅ histórico: PR #19 integrado e tag `v2.0.0` (nomes antigos `ghs-*`/`githubreposync`) |
| Rename RepoDeck (`2.1.0`, crates `repodeck-*`, binários `repodeck`/`repodeck-server`) | ✅ PR #25 mergeado; `Cargo.toml` em `2.1.0`; variáveis `REPODECK_*` com fallback legado (v1 Python também aceita) |
| Auditoria linha por linha com agentes (backend, desktop, repo/CI/pacote/legado) | ✅ 2ª rodada corrigida e validada sem GUI (ver `docs/REVIEW-2026-12-25.md`) |
| Remoção do código Python/JS do `master` | ⬜ pós 1–2 releases estáveis da v2 (v1.0.1 preservada em `release/v1.x`) |

> Correções da auditoria linha por linha (2ª rodada) documentadas em
> `docs/REVIEW-2026-12-25.md`: flags persistentes com busy/rollback, token sem
> disputa de task, sugestões sem vazamento entre itens, prefs XDG com fallback
> seguro, lock privado 0700/`O_NOFOLLOW` e CI de release com guarda de tag/versão.


> Evolução M5–M8 concluída na v2.0.0: backend Rust, servidor Axum e desktop
> GPUI Kit validados por dual-run Python × Rust (respostas JSON, estado em
> disco, backups, rollback e leitura cruzada de estado); empacotamento
> Linux/macOS/Windows e `release.yml` validados nos três runners; cutover
> aprovado e executado com merge do PR #19 e tag `v2.0.0` (ver
> [MIGRATION-v2.md](MIGRATION-v2.md)).

## Comandos de verificação atuais

```bash
source "$HOME/.cargo/env"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p repodeck-desktop
cargo build -p repodeck-server
.venv/bin/python scripts/dual_run/dual_run.py
bash packaging/linux/package.sh target/debug/repodeck
bash packaging/macos/package.sh target/debug/repodeck
# v1 continua intacta:
.venv/bin/python -m pytest tests/ -q
node --test tests/js/*.test.mjs
# gate completo de cutover:
scripts/cutover_check.sh
```