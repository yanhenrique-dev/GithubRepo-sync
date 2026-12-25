# Plano de reescrita — RepoDeck em Rust + GPUI Kit 1.1.0

> **Status:** concluído na v2.0.0 — backend/servidor/desktop Rust, dual-run
> Python × Rust, empacotamento Linux/macOS/Windows e cutover em `master` com
> tag `v2.0.0` (código Python/JS da v1.0.1 preservado como legado compatível).
> **Data:** 2026-12-23 · **Versão:** RepoDeck 2.0.0
> **Premissa de nomenclatura:** "Rush" neste documento significa **Rust** — o
> GPUI Kit 1.1.0 é uma biblioteca Rust e o pedido combina frontend GPUI Kit
> com backend completo em Rust. Se "Rush" for outra coisa, este plano precisa
> ser revisto antes da implementação.

## 0. Resumo executivo

A reescrita será feita em **dois produtos no mesmo workspace Rust**:

1. **`repodeck-server`** — backend completo em Rust (Tokio + Axum),
   mantendo o contrato HTTP v1 (`/api/*`), a autenticação do modo remoto, o
   estado em disco compatível e todas as regras do motor de atualização.
2. **`repodeck`** — aplicativo desktop nativo com frontend **GPUI Kit
   = 1.1.0**, substituindo a SPA vanilla e o navegador, com Biblioteca,
   Atividade, Preferências, bandeja do sistema, notificações, acessibilidade
   AccessKit e empacotamento por plataforma.

O código Python atual vira **oráculo de paridade** durante a migração: os
mesmos cenários rodam contra a versão Python e a versão Rust, comparando JSON,
arquivos em disco, backups e recuperação de falhas. O lançamento `v2.0.0`
acontece só quando a matriz de paridade estiver 100% verde. O branch
`release/v1.x` permanece disponível para rollback e correções críticas.

**Princípio:** nenhuma funcionalidade é perdida; toda melhoria é registrada
como decisão explícita (ADR) ou item da seção 5.

---

## 1. Pesquisa e decisões tecnológicas

### 1.1 O que foi verificado sobre o GPUI Kit 1.1.0

Fontes consultadas em 2026-12-23:

- Site oficial: <https://gpui-kit.com/>
- Getting Started: <https://gpui-kit.com/docs/getting-started>
- Instalação: <https://gpui-kit.com/docs/installation>
- Release v1.1.0: <https://github.com/longbridge/gpui-kit/releases/tag/v1.1.0>
- Testes: <https://gpui-kit.com/docs/test>
- Driver de UI: <https://gpui-kit.com/docs/driver>
- Acessibilidade: <https://gpui-kit.com/docs/accessibility>
- Empacotamento: <https://gpui-kit.com/docs/packaging>
- Auto-update: <https://gpui-kit.com/docs/auto-update>
- Notificações do sistema: <https://gpui-kit.com/docs/system-notification>
- i18n: <https://gpui-kit.com/docs/i18n>
- Componentes: <https://gpui-kit.com/component> (ex.: `data-table`, `dock`,
  `list`, `notification`, `progress`, `settings`, `input`)

Fatos relevantes:

- **Rust UI framework de produção da Longbridge**, Apache-2.0, 75+ componentes
  e primitives, temas claro/escuro, acessibilidade AccessKit, testes de
  integração de UI, driver de janela real, empacotamento desktop e suporte
  opcional a WebAssembly.
- **Versão 1.1.0** publicada em 21/12/2026, sem breaking changes em relação a
  1.0.0. Mudanças úteis para nós: seleção múltipla em `Table`/`List`/`Tree`,
  reordenação de `TabBar`, bottom dock opcional, `accessibility_id` em todo
  componente rotulado, correções de input/seleção/diálogos/RTL e coreano.
- **Engines:** GPUI oficial 0.3.0 por padrão (`gpui-pre`) e GPUI Fast 0.1.24
  opcional (`features = ["gpui-fast"]`). O plano usa o engine padrão na
  primeira versão; `gpui-fast` só entra após benchmark no spike do M0.
- **Toolchain mínima:** **Rust 1.100+** (o grafo atual usa
  `gpui-pre-macros` 0.3.16 com `str::trim_prefix`), edição 2024 no crate do Kit.
- **Dependência única:** `gpui-kit = "=1.1.0"` (pin exato para evitar que um
  minor do Kit mude o GPUI por baixo). `use gpui_kit::*;` reexporta GPUI;
  componentes ficam em `gpui_kit::component`.
- **Linux (Ubuntu 24.04 como referência):** precisa de toolchain C/C++/Clang,
  `libfontconfig-dev`, `libwayland-dev`, `libwebkit2gtk-4.1-dev`,
  `libxkbcommon-x11-dev`, `libx11-xcb-dev`, `libssl-dev`, `libzstd-dev`,
  `libasound2-dev` (feature `speech`), `vulkan-validationlayers`, `libvulkan1`,
  além de sessão Wayland/X11 com driver Vulkan funcional. No CachyOS/Arch,
  instalar os equivalentes dos pacotes de desenvolvimento.
- **Modelo de estado:** `Entity<T>` compartilhado, `Context<T>` para
  `read/update/notify`, `cx.spawn` (foreground) e `cx.background_spawn`
  (background), `Task<T>` cuja queda cancela o trabalho. `gpui_kit::init(cx)`
  deve rodar uma vez antes de janelas/componentes; `gpui_kit::open_window`
  embrulha a view em `Root`, que hospeda diálogos, sheets e notificações.
- **Testes:** `#[gpui_kit::test]` + `TestAppContext` para entidades, ações,
  eventos e tasks; testes de UI headless com `gpui_kit::test`; driver real
  (`gpui_kit::driver`, feature `driver`) para cliques, teclado, screenshots e
  gravações sem mover o ponteiro. O driver só liga com feature habilitada +
  build com debug assertions (ou `driver-in-release`) + `GPUI_KIT_DRIVER`.
- **Empacotamento:** o Kit não gera instalador; o app é dono de ícone,
  identidade, recursos, assinatura e formato: macOS `.app`/DMG, Windows
  Inno Setup/`.exe` ou ZIP portátil, Linux `.deb`/`.tar.gz` com desktop entry.
- **Auto-update:** o Kit fornece UI/tasks, mas política, verificação,
  instalação e recuperação são do app/distribuição. A v1 não tinha
  auto-update; na v2.0.0 mantemos atualização manual (release + checksums) e
  deixamos `self_update` apenas para binário portátil em versão futura.
- **i18n:** `rust-i18n` 4.2+; o Kit traz locales de componente em en/zh/it
  (e coreano no 1.1). A UI é pt-BR; vamos manter um `locales/ui.yml` próprio
  com chaves do app e overrides de `gpui_component` para pt-BR.

### 1.2 Stack Rust escolhida

Versões exatas serão fixadas no `Cargo.lock` do M0; a tabela define o papel de
cada família de crates, sem inventar números.

| Camada | Escolha | Motivo |
|---|---|---|
| Runtime async | `tokio` (rt-multi-thread, fs, sync, time, signal, process) | Base do Axum, reqwest e tasks de background |
| HTTP server | `axum` + `tower` / `tower-http` | Rotas tipadas, middlewares de auth/headers/compressão, body limits |
| HTTP client | `reqwest` + `rustls` (sem OpenSSL) | API do GitHub, download streaming, timeouts, redirects manuais |
| Serialização/contrato | `serde`, `serde_json`, `utoipa` + `schemars` | JSON compatível v1 + snapshot OpenAPI gerado e testado |
| Erros | `thiserror` | Erros de domínio tipados; tradução HTTP em um único lugar |
| Validação/URL | `url`, `regex`, `percent-encoding` | Parsing estrito de GitHub URL, branch e nomes |
| FS/dados | `tempfile`, `fs4`/`fd-lock`, `zip`, `walkdir`, `glob`/`globset` | Escrita atômica, locks entre processos, ZIP seguro, cleanup |
| Caches | `moka` (ou cache LRU/TTL próprio) | Cache de commit/branch/cota com TTL e limite de entradas |
| Observabilidade | `tracing`, `tracing-subscriber`, `tracing-appender` | Log estruturado, ring buffer para a UI e log em arquivo opcional |
| CLI/config | `clap`, `dotenvy`, `directories` | Binários, `--host/--port`, `.env` e diretórios XDG |
| Segurança | `subtle`/`hmac`, `secrecy`/`zeroize` (opcional), `rand` | Comparação de token em tempo constante, segredo não logável |
| UI desktop | **`gpui-kit = "=1.1.0"`** + `rfd` para seletor de pasta (se necessário) | Frontend nativo, componentes prontos, AccessKit |
| Bandeja/OS | `ksni` (Linux/KDE SNI) e/ou `tray-icon`; `single-instance`/lock próprio | Preservar bandeja e instância única sem depender do Kit |
| i18n | `rust-i18n` 4.2+ | pt-BR do app + overrides de componentes do Kit |
| Testes | `cargo-nextest`, `insta`, `wiremock` (ou mock server próprio), `proptest`, `tempfile` | Unitários, snapshots, HTTP simulado, propriedades, FS real |
| Qualidade | `rustfmt`, `clippy`, `cargo-deny`, `cargo-audit`, `cargo-machete`, `cargo-llvm-cov` | Lint, licenças/avisos, deps mortas, cobertura |

### 1.3 Decisões arquiteturais que viram ADRs no M0

1. **Backend único, duas cascas:** o desktop fala com a mesma camada de
   aplicação por um trait `Backend` (`LocalBackend` in-process ou
   `RemoteBackend` via HTTP). O servidor Axum é uma casca fina sobre a mesma
   aplicação.
2. **Compatibilidade de estado em primeiro lugar:** formatos de
   `repos.json`, `.ghreposync/state.json`, `.ghreposync/config.json`,
   backups `.bak-*`, journals `.ghreposync-journal-*.json` e aliases legados
   são preservados byte a byte (ou lidos/escritos de forma compatível).
3. **Web UI sai na v2.0.0, API fica:** o frontend oficial passa a ser o app
   GPUI; o servidor continua expondo a API v1 para automação e modo
   cliente/servidor. O frontend web antigo fica congelado no branch/tag
   `v1.x` e só é removido no cutover.
4. **Modo remoto vira modo cliente/servidor nativo:** `repodeck-server`
   com `--allow-remote` + token; o app GPUI pode conectar a esse servidor
   (`RemoteBackend`) ou rodar embutido (`LocalBackend`). O login por token e a
   autenticação Bearer/header/cookie continuam.
5. **Sem banco de dados:** persistência local em JSON atômico + journal, como
   na v1, mas com abstrações testáveis de `Clock`, `Fs`, `ProcessLock` e
   `StateStore`.
6. **Plataformas:** Linux (prioridade, CachyOS/KDE + Ubuntu), depois macOS 15+
   e Windows 10+; CI cobre os três sistemas.

---

## 2. Inventário de funcionalidades — contrato de paridade

Tudo abaixo é obrigatório na v2.0.0. A coluna "fonte atual" serve de mapa para
portar testes e comportamentos.

### 2.1 Contrato HTTP v1 (servidor)

| Método | Rota | Comportamento |
|---|---|---|
| GET | `/api/health` | `{ok, service: "RepoDeck", version}` |
| GET | `/api/auth` | `{remote, authenticated}` |
| POST | `/api/auth` | Login no modo remoto; emite cookie HttpOnly `ghreposync_remote` (SameSite=Strict, Secure em HTTPS) |
| GET | `/api/scan?path=` | Itens da pasta + mapping/state/config; `local_sha`, `can_rollback`, `last_check` |
| GET | `/api/check?path=` | Consulta GitHub por item, paralelo (semáforo 5), ordem preservada, timeout 60s/item, máximo 1000 itens; erro por linha |
| POST | `/api/map` | Salva `{path, name, url, branch?}`; valida URL GitHub/nome/branch; `branch_explicit` |
| POST | `/api/mode` | Alterna `{path, zip_only}` |
| POST | `/api/backup` | Alterna `{path, backup}` |
| POST | `/api/update` | Atualiza `{path, name}` com branch/commit verificado, progresso, backup, tamanhos/velocidade |
| POST | `/api/rollback` | Reverte para o `.bak`, fallback para o outro modo de artefato |
| GET | `/api/suggest?q=` | Candidatos owner/repo por nome (Search API ordenada por ⭐) |
| GET | `/api/token` | Status do token e cota; nunca devolve o token |
| POST | `/api/token` | Salva PAT no `.env` local (0600, atômico) |
| DELETE | `/api/token` | Remove token do `.env` e da memória |
| GET | `/api/progress` | Progresso ativo de download (`active`, `name`, `downloaded`, `total`, `percent`) |
| GET | `/api/log` | Linhas do log em memória (ring buffer de 300) |

Incluir também: `favicon/static` legado durante transição, `/openapi.json`,
respostas de erro `{detail: "..."}` com sanitização de 500, `429 + Retry-After`,
`401` de token inválido, `403` de origem/remoto/host, `400` de validação,
`502` de falha remota, headers de segurança (`nosniff`, `X-Frame-Options`,
`Referrer-Policy`, `Permissions-Policy`, CSP enquanto houver web legado),
gzip e `Cache-Control` para `/static`.

### 2.2 Motor de arquivos e atualização

- **Scan:** pastas extraídas + `.zip` na base; ignora dotfiles, symlinks e
  backups gerados (`*.bak-YYYYMMDD-HHMMSS[-micro][-uuid]`), mantém nomes
  legítimos `*.bak-*`; limite 5000 entradas; usa `repos.json` mesmo sem
  artefato local.
- **Detecção de owner/repo:** convenção `owner__repo`; URL do mapping;
  metadados dentro de ZIP/pasta sem rede (prefixo limitado a 64 KiB por
  arquivo; limites de 50k entradas / 10k arquivos / 512 MiB descomprimidos):
  `package.json` (objeto ou string, fallback homepage), `pyproject.toml`,
  `Cargo.toml`, `go.mod`, README com URL GitHub; blacklist de owners; remoção
  de sufixo de branch (`-main`, `-master`, `-develop`, etc.); `tried`/`notes`.
- **Check remoto:** API GitHub commits/branches; branch explícita não cai para
  default; sem branch explícita tenta branch mapeada e depois resolve a branch
  padrão real e persiste com `branch_explicit=false`; detecta `canonical_url`
  (rename) e atualiza mapping sem sobrescrever mapping manual novo; cache de
  commit 10 min/512 entradas, branch padrão 1 h, cota 60 s; invalidação em
  troca de token ou update; `fetch_remote` com 401/403/429 tipados e
  `Retry-After`; branch codificada (`quote`) e regex estrita.
- **Update:** baixa zipball do commit verificado (URL HTTPS, hosts permitidos,
  sem credenciais/porta custom, bloqueio de DNS rebinding/IP privado/loopback/
  link-local/metadata, redirect manual até 10 revalidando URL/host, máximo
  500 MB, deadline 300 s, streaming com estatísticas de bytes/velocidade);
  extração Zip-Slip-safe com limites de 50k entradas e 2 GiB descomprimidos;
  troca atômica de pasta com journal fsync (`prepared`/`swapped`), backup
  timestamped ou swap temporário sem backup, restauração em falha; retenção de
  backups mantendo o mais novo e o mais antigo; swap de `.zip` no modo Só-ZIP;
  limpeza de temporários e diretórios de download; locks por repo e
  serialização de updates concorrentes; validação estrita de `name` sem
  traversal/glob.
- **Rollback:** restaura o backup mais antigo/adequado (segundo a v1), ignora
  backups manuais, tenta o outro modo (pasta ↔ zip) quando necessário, limpa
  `local_sha`, preserva backup se salvar estado falhar, não apaga o alvo em
  caso de erro.
- **Recuperação:** journals `.ghreposync-journal-*.json` e legados
  `.alldown-journal-*.json`; reconciliação no scan (journals > 30 s) e antes de
  update/rollback; journal ilegível fica para inspeção manual; arquivos
  `.corrupt-*` preservados.

### 2.3 Persistência, configuração e migração

- `<base>/repos.json`: mapping `{name: {url, branch?, branch_explicit?}}`,
  aceita valor string legado; escrita atômica com `.bak`.
- `<base>/.ghreposync/state.json`: SHAs separados `dir_sha`, `zip_sha`,
  `local_sha` legado, ponteiros `backup_path`, `dir_backup_path`,
  `zip_backup_path`, `last_check`; `.bak` de segurança; quarentena de JSON
  corrompido; limite 4 MiB; rejeição de symlink; escrita tmp+fsync+rename 0600.
- `<base>/.ghreposync/config.json`: `{zip_only, backup}` com coerção estrita de
  booleanos; default `false/true`.
- **Migração:** `.alldown/` → `.ghreposync/` automática e atômica na primeira
  leitura/escrita; chaves de UI legadas `alldown.*` → `ghreposync.*` (no
  navegador antigo) e preferências nativas em arquivo de configuração XDG.
- **Configuração do processo:** `.env` local com prioridade para nomes novos
  `REPODECK_*` e fallback legado `GHREPOSYNC_*`/`ALLDOWN_*`/`REPOREFRESH_PORT`; portas
  1024–65535; host loopback por padrão; `REPODECK_ALLOW_REMOTE=1` exige
  `REPODECK_REMOTE_TOKEN` de 16+ `[A-Za-z0-9_-]`; log file opcional;
  `GITHUB_TOKEN` só em `.env` 0600, nunca logado/exibido; `.env` escrito via
  `mkstemp`+fsync (melhoria).

### 2.4 Segurança

- Middleware local-only: host allowlist (`127.0.0.1`, `localhost`, `::1`),
  validação de Host header, cliente loopback (IPv4/IPv6 mapeado), origem/CSRF
  em métodos mutantes.
- Modo remoto: token obrigatório no boot e em todo `/api/*` (exceto
  `/api/auth`), comparação em tempo constante, Bearer, `X-Ghreposync-Token`
  (e legado `X-Alldown-Token` durante 1.x), cookie HttpOnly emitido por login.
- Base path: rejeita diretórios de sistema (`/`, `/etc`, `/usr`, `/bin`,
  `/boot`, `/dev`, `/proc`, `/sys`, `/root`, `/var/lib` etc.) e confina
  operações à base; symlinks não seguidos.
- Erros internos: JSON sanitizado, detalhe técnico só no log; nunca vaza
  token/caminho sensível em resposta; limites de body/JSON/tamanho.
- CI: varredura de segredos, `cargo-deny`/`cargo-audit`, dependências
  fixadas, sem `unsafe` nos crates próprios (`#![forbid(unsafe_code)]`).

### 2.5 Interface web atual (a portar para GPUI Kit)

- **Shell:** topbar com marca, navegação Biblioteca/Atividade/Preferências,
  botão de tema, badge de conexão GitHub API (status/cota), região viva única
  para anúncios, link "pular para conteúdo", foco visível, redução de
  movimento, tema claro/escuro persistido, sem inline style/CSP.
- **Biblioteca:** campo de caminho + scan automático (debounce 700 ms) +
  botão de pasta; cards de resumo (todos, atualizar, em dia, atenção) que
  filtram; fila "Para revisar" (sem dono/erro); filtros Todos/Atualizar/Em
  dia + busca com debounce 150 ms; tabela densa com nome, branch, SHA local
  (7 chars), commit remoto, status/tags, ações; formulário inline de
  mapeamento com URL/branch, sugestões, rascunho preservado por linha;
  ações checar, atualizar (confirmação citando backup), reverter
  (confirmação/disabled sem backup), lote "Atualizar pendentes (N)";
  confirmações em dois cliques/Escape; toasts com pausa no hover, barra de
  progresso determinada/indeterminada, tamanho/velocidade; estados vazios,
  skeleton e erros; atualização em lote com render cirúrgico; atalhos E
  (escanear) e C (checar) com opt-out e sem disparar em inputs; Enter salva
  mapa; proteção de rascunho não salvo ao fechar.
- **Atividade:** log selecionável, botão atualizar, polling de 8 s só na
  view; progresso e status.
- **Preferências:** switches Detecção automática, Modo Só-ZIP, Backup,
  Atalhos; card de conexão GitHub com input mascarado, salvar/remover token,
  status/cota, nota sobre branch/commit/token; persistência por pasta no
  servidor (`config.json`).
- **Erros/indeterminados:** `ApiError` com códigos `TIMEOUT`/`NETWORK`/`HTTP`;
  operação destrutiva com timeout/rede incerta faz **uma reconsulta** antes de
  declarar falha/sucesso; erro HTTP mostra `detail` do servidor; resposta sem
  `detail` cai em `HTTP <status>`.
- **Layout:** todas as telas anteriores têm que existir no app nativo; não há
  obrigação de copiar CSS/DOM, mas a hierarquia, textos pt-BR e fluxos sim.

### 2.6 Bandeja, launcher e operação

- Execução em terminal e como app com bandeja (Linux/KDE Plasma via SNI,
  fallback pystray/GTK; fallback headless se não houver bandeja).
- Ícone na bandeja: abrir (antes navegador; agora janela nativa), reiniciar
  servidor/serviço, sair; lock de instância única; detecção de porta aberta;
  reutilização de segunda execução para focar janela; notificações de erro;
  logs por porta; atalho `.desktop` criado/atualizado (e remoção do atalho
  legado `reporefresh.desktop`).
- Launcher `repodeck.sh` (auto-reparável na v1) é substituído por
  binário Rust empacotado; alias legado pode redirecionar para o binário
  durante uma versão.

### 2.7 Baseline de testes atual a preservar

- **201 testes Python** (backend, contrato, segurança, concorrência,
  recuperação, regressões, estado, settings, token, updater store, auth remota).
- **54 testes JS** (render/formatação/erros/contadores/fila/stat-cards/
  migração localStorage, detecção de 401 local x remoto).
- **Meta de paridade:** todo comportamento coberto por teste v1 vira teste
  Rust equivalente (unitário, integração, UI ou fixture); nenhum caso pode
  ser apenas "testado manualmente".

---

## 3. Arquitetura alvo

### 3.1 Workspace Rust

```text
repodeck/
├── Cargo.toml                  # workspace, resolver=2, edição 2024, rust-version=1.100
├── rust-toolchain.toml         # canal estável/MSRV + rustfmt + clippy
├── Cargo.lock                  # versionado
├── crates/
│   ├── repodeck-domain/             # tipos, newtypes, validação, regras puras, erros
│   ├── repodeck-application/        # casos de uso, portas (traits), eventos, DTOs
│   ├── repodeck-adapters/           # state FS, scanner/zipmeta, github reqwest,
│   │                           # updater zip/swap/journal, settings/.env, logging
│   ├── repodeck-server/             # Axum: rotas v1, auth, middlewares, OpenAPI
│   ├── repodeck-desktop/            # GPUI Kit 1.1.0: app, views, componentes, tema, i18n
│   ├── repodeck-platform/           # tray, single-instance, desktop entry, file dialog
│   └── repodeck-testkit/            # fakes, fixtures, servidor mock, faults de FS
├── crates/repodeck-desktop/locales/
│   └── ui.yml                  # pt-BR do app + overrides gpui_component
├── tests/fixtures/             # snapshots JSON/OpenAPI, estados, ZIPs, pastas
├── docs/
│   ├── REWRITE-RUST-GPUI.md    # este plano
│   ├── PARITY.md               # matriz viva (checkbox por funcionalidade)
│   ├── adr/                    # decisões arquiteturais numeradas
│   └── ...
└── .github/workflows/
    ├── ci.yml
    └── release.yml
```

### 3.2 Regra de dependência

```text
repodeck-domain (puro, sem Tokio/IO/rede)
    ▲
repodeck-application (portas + casos de uso; async)
    ▲                       ▲
repodeck-adapters            repodeck-server (Axum) ──┐
    ▲                                        ├── binários:
repodeck-desktop (GPUI) / repodeck-platform            │   repodeck
    ▲                                        │   repodeck-server
    └── fala com Backend (Local ou Remote) ──┘
```

- `repodeck-domain`: `BasePath`, `RepoName`, `Owner`, `RepoSlug`, `CommitSha`,
  `BranchName`, `GithubUrl`, `ScanItem`, `CheckedItem`, `UpdateRequest`,
  `ProgressEvent`, `DomainError` (com `RateLimited { retry_after }`,
  `InvalidToken`, `BranchMissing`, `RemoteFailed`, `ForbiddenBase`, ...).
- `repodeck-application`: `ScanBase`, `CheckAll`, `SuggestRepos`, `UpdateArtifact`,
  `RollbackArtifact`, `TokenService`, `AuthService`, `ProgressBroadcast`;
  traits `RepoStore`, `Remote`, `ArtifactStore`, `Discovery`, `Clock`,
  `EventSink`. Sem `axum`, sem `gpui`, sem `reqwest`.
- `repodeck-adapters`: implementações reais + fakes em `repodeck-testkit`.
- `repodeck-server`: rotas finas, `AppState` com `Arc<dyn ...>`, tradução de erros
  para HTTP em um lugar só, compressão/headers/auth/rate limits.
- `repodeck-desktop`: não contém regra de negócio; renderiza estado e chama
  `Backend`.

### 3.3 Contratos e tipos (melhoria sobre a v1)

- Newtypes validados na construção (`try_from`) em vez de strings validadas em
  vários pontos; `#[serde(transparent)]` para manter JSON idêntico.
- DTOs de resposta em `repodeck-application::dto` com `#[serde(rename_all =
  "snake_case")]` e campos opcionais como `Option` com `#[serde(default)]`,
  espelhando `core/contract.py`. Snapshot `openapi.json` gerado por `utoipa` e
  comparado por teste (caminhos + schemas + exemplos).
- Erros de domínio com `thiserror`; `IntoResponse` só em `repodeck-server`; log
  técnico em `tracing`, mensagem pública sanitizada.
- Contrato de progresso vira **event bus** (`tokio::sync::broadcast` +
  snapshot para `/api/progress`): o desktop assina eventos sem polling de
  250 ms; o endpoint HTTP continua existindo para compatibilidade.
- IDs e segredos: `SecretString` sem `Debug`/`Display`; token nunca entra em
  log, erro ou snapshot.

### 3.4 Concorrência e cancelamento

- Runtime Tokio; cada operação de UI cria `Task` com `CancellationToken`
  (cancelada ao fechar janela/trocar de pasta/sair).
- I/O de disco e ZIP em `spawn_blocking`/pool dedicado; nunca bloquear o
  thread de render do GPUI.
- Check em lote com `Semaphore(5)`, timeout por item (60 s), timeout global de
  update (30 s para consulta remota, 300 s para download), `join_all` com
  ordem preservada e erro por item.
- Locks: ordem fixa documentada (HTTP/application update lock → updater repo
  lock → state base lock), com `DashMap`/mapa de locks limitado e limpeza;
  lock de arquivo entre processos (`fs4`) para coexistência CLI/GUI daemon.
- Cache TTL/limite para GitHub (`moka`): commit 10 min/512, branch 1 h,
  cota 60 s; invalidação explícita em troca de token/update.

### 3.5 Persistência e portabilidade

- `StateStore` com abstração de FS injetável (`FsOps`) para testar falhas em
  cada passo: `mkstemp` no mesmo diretório, `fchmod(0600)`, `write_all`,
  `sync_all`, `rename`, fsync do diretório; rejeição de symlink em cada
  componente; limite de 4 MiB; `.bak`; quarentena.
- Swap de artefatos: journal JSON com `phase` (`prepared`/`swapped`), paths
  confinados, fsync antes/depois; recuperação idempotente; no Windows,
  estratégia de rename/backup testada (rename de arquivo existente não é
  idêntico ao Unix; abstrair `replace_file`/fallback).
- Migração `.alldown` → `.ghreposync` automática; leitura dos dois formatos
  durante a transição; nunca apagar dados antigos sem backup.
- Caminhos Unicode e Windows (separadores, drive letters, case-insensitivity)
  entram na suíte de propriedades.

### 3.6 Servidor e modo remoto

- `repodeck-server` com `clap` (`--host`, `--port`, `--allow-remote`,
  `--remote-token`, `--log-file`), lendo `.env` e variáveis de ambiente;
  `tower-http` para compressão, limites, timeout, trace; middlewares na mesma
  ordem lógica da v1.
- Auth: extrair token de Bearer / `X-Ghreposync-Token` /
  `X-Alldown-Token` (legado) / cookie; `subtle` para comparação; login emite
  cookie HttpOnly/SameSite=Strict/Secure em HTTPS; CORS não é aberto.
- OpenAPI em `/openapi.json` + snapshot versionado; teste de contrato
  comparando respostas reais (sucesso e erro) contra JSON Schema/DTO.
- `GET /api/check` continua compatível na v1; internamente o caso de uso é
  comando explícito e a persistência de branch/rename é isolada (melhoria
  endereça issue #6 sem quebrar clientes antigos).

### 3.7 Backend para o desktop (trait)

```rust
#[async_trait::async_trait]
pub trait Backend: Send + Sync + 'static {
    async fn health(&self) -> Result<Health>;
    async fn scan(&self, path: BasePath) -> Result<ScanResponse>;
    async fn check(&self, path: BasePath) -> Result<CheckResponse>;
    async fn map(&self, req: MapRequest) -> Result<()>;
    async fn suggest(&self, q: String) -> Result<Vec<Suggestion>>;
    async fn update(&self, req: UpdateRequest) -> Result<UpdateResponse>;
    async fn rollback(&self, req: RollbackRequest) -> Result<RollbackResponse>;
    async fn set_mode(&self, path: BasePath, zip_only: bool) -> Result<()>;
    async fn set_backup(&self, path: BasePath, backup: bool) -> Result<()>;
    async fn token_status(&self) -> Result<TokenStatus>;
    async fn set_token(&self, token: SecretString) -> Result<()>;
    async fn delete_token(&self) -> Result<()>;
    async fn progress(&self) -> Result<ProgressResponse>;
    async fn log(&self) -> Result<Vec<String>>;
    fn subscribe_progress(&self) -> broadcast::Receiver<ProgressEvent>;
}
```

- `LocalBackend` chama `repodeck-application` em processo (padrão do app desktop).
- `RemoteBackend` usa `reqwest` contra `server_url` + token, com login em 401
  e retry único do pedido original (equivalente ao `api.js`).
- `AppState` escolhe backend por configuração (local ou servidor remoto);
  salvar URL/token do servidor remoto em config XDG com segredo protegido
  (keyring opcional; nunca logar).

---

## 4. Frontend nativo com GPUI Kit 1.1.0

### 4.1 Estrutura do app

- `application().with_assets(gpui_kit::assets::Assets).run(|cx| { gpui_kit::init(cx); ... })`
  com `open_window(WindowOptions::default(), cx, ...)`; view raiz mínima
  envolta pelo `Root` do Kit para diálogos/notificações.
- Entidades GPUI:
  - `AppState` (backend, pasta atual, view ativa, tema, toasts, foco global).
  - `LibraryState` (rows, filtro, busca, drafts de URL/branch, confirmações,
    mapa aberto, progresso, busy).
  - `ActivityState` (linhas de log, task de polling só enquanto a view está
    ativa).
  - `SettingsState` (switches, token input mascarado, status/cota, nota).
  - `ConnectionState` (Local x Remote, login 401, health).
- Tasks: `cx.spawn` para operações que atualizam Entity; `cx.background_spawn`
  para trabalho pesado; guardar `Task` no estado para cancelar ao trocar de
  pasta/fechar; nunca segurar `&mut Window`/`&mut Context` através de `.await`.
- View-model puro em módulo separado (`library_model.rs`) com
  `classify_row`, `status_info`, `compute_counts`, `visible_rows`,
  `queue_rows`, `format_size`, `format_speed`, `short_sha` — porte direto dos
  testes JS, testável sem GPU.

### 4.2 Mapa de componentes GPUI Kit

| Tela / função atual | Componente(s) GPUI Kit 1.1.0 | Observações |
|---|---|---|
| Janela, tema, notificações/diálogos | `open_window`, `Root`, `Theme`, `Notification`, `Dialog`, `AlertDialog` | `Root` já monta overlays; `init(cx)` antes de tudo |
| Topbar/navegação | `TitleBar`/layout custom, `TabBar` ou botões, `Icon`/`IconName`, `Label`, `Badge`/`Tag`, `Tooltip` | Badge de token com status/cota; tema claro/escuro |
| Cards de resumo/filtros | `GroupBox`/cards estilizados, `Button`/`ToggleGroup`, `Tag` | Cards clicáveis com `aria`/estado selecionado |
| Campo de pasta + busca | `Input` + `InputState`, `InputGroup`; seletor de pasta nativo via `rfd`/prompt do GPUI | Manter digitação de caminho e debounce; botão "Selecionar pasta" |
| Fila "Para revisar" | `List`, `Empty`, `Collapsible`/`Accordion`, `Tag` | Itens sem dono/erro com formulário inline |
| Tabela da biblioteca | **`DataTable` + `TableState` + `TableDelegate`** (`gpui_kit::component::table`) | Scroll virtual, colunas redimensionáveis/ordenáveis, render custom de células, menu de contexto; seleção múltipla disponível no 1.1.0 |
| Formulário de mapeamento | `Input`, `InputState`, `Button`, `List`/`Popover` de sugestões, `Form`/`InputGroup` | Draft por linha; Enter salva; URL/branch validados |
| Ações (checar/atualizar/reverter/lote) | `Button`/`IconButton`, `DropdownButton`/`Menu`, `Tooltip`, `Kbd` | Confirmações em `AlertDialog`; disabled sem backup |
| Progresso/toasts | `Progress` (determinado/indeterminado), `Notification` tipos info/success/warning/error, `Spinner` | Auto-dismiss/hover; progresso via evento; opcional `.system()` quando janela inativa |
| Estados vazios/loading | `Empty`, `Skeleton`/`Shimmer` | Textos pt-BR equivalentes |
| Log/Atividade | `VirtualList`/`Scrollable`, `TextView` ou lista mono selecionável, `Clipboard` | Polling 8 s só enquanto a view está ativa |
| Preferências | **`Settings`** (`SettingPage`, `SettingGroup`, `SettingItem`, `SettingField`), `Switch`, `Input` mascarado com `mask_toggle`, `Button`, `Tag` | Switches Auto/Modo/Backup/Atalhos; token mascarado; quota/status |
| Navegação por teclado/atalhos | `KeyBinding`, `Action`, `FocusHandle`, `Kbd`, `FocusTrap` | E/C com opt-out; Enter/Escape; foco inicial e anéis visíveis |
| Bandeja do sistema | crate separado (`ksni` Linux/KDE, `tray-icon` Windows/macOS) | GPUI Kit não fornece bandeja; itens Abrir janela/Reiniciar/Sair |

### 4.3 Tema e identidade visual

- Preservar a identidade do `docs/STYLEGUIDE.md` (tema claro/escuro,
  acentos, estados success/warning/danger/info, densidade de ferramenta,
  tipografia Inter embarcada) mapeando tokens semânticos para `Theme` do GPUI
  Kit; onde o CSS usava borda/sombra de 0.5px, adaptar para elevação nativa
  equivalente documentando o desvio.
- Tema inicial pelo sistema (`cx`/plataforma), alternância manual persistida
  em preferências; respeitar redução de movimento do SO se disponível.
- Fontes/ícones: fontes Inter já existentes podem ser embarcadas via assets;
  ícones do Kit (`IconName`) ou assets próprios; `gpui_kit::assets::Assets`
  para recursos padrão.

### 4.4 Fluxos e regras de UI (paridade)

- **Scan automático:** colar/editar caminho válido agenda scan (700 ms); se
  `auto` ligado, encadeia check; cancelar tasks anteriores.
- **Busca/filtros:** debounce 150 ms; filtros não perdem texto digitado;
  contadores e fila derivam do mesmo `classify_row` (fonte única).
- **Update/rollback:** confirmação explícita; update cita backup; se
  `TIMEOUT`/`NETWORK` (indeterminado), reconsulta uma vez com `settle_by_recheck`
  antes de reportar; erro HTTP definitivo reporta direto; nunca perde draft de
  URL/branch; updates em lote atualizam linha in-place sem reconstruir tudo.
- **Progresso:** assina `subscribe_progress`; `Progress` determinado quando há
  `total`/`percent`, senão indeterminado; mostra tamanho/velocidade no toast.
- **Atalhos:** E e C sem modificador quando `shortcuts` ativo, fora de inputs,
  sem `repeat`; Escape fecha mapa/confirmações.
- **Fechar com rascunho:** diálogo de confirmação se houver URL/branch não
  salvo (equivalente ao `beforeunload`).
- **Acessibilidade:** todo controle com role/nome/estado/ações AccessKit;
  `accessibility_id` em componentes rotulados (1.1.0); ordem de foco lógica;
  uma região de status/notificação consistente; textos de erro associados ao
  campo; alvos de toque/foco adequados; testar árvore AccessKit em testes UI.
- **i18n:** UI pt-BR; `rust-i18n` + `locales/ui.yml` com override de strings
  do `gpui_component` (ex.: calendário, seleção, botões padrão) para pt-BR;
  textos técnicos preservam nomes de campos/API.

### 4.5 Testes de UI

1. **View-model puro** (`#[test]`): todos os 54 casos JS portados (formatação,
   contadores, classificação, fila, render model, erros, storage/migração).
2. **`#[gpui_kit::test]` + `TestAppContext`:** entidades, ações, foco,
   subscriptions, tasks canceladas, `InputState`, `AlertDialog`,
   `Notification`.
3. **UI integration headless:** renderizar `LibraryView`/`SettingsView` com
   backend fake, simular cliques/teclado/scroll, verificar estado, foco,
   layout e árvore AccessKit (papéis, nomes, `accessibility_id`).
4. **Driver real:** habilitar `features = ["driver"]` em job de CI com display
   virtual (ou nightly/local) e rodar cenários de screenshot/click/typing com
   `GPUI_KIT_DRIVER=socket:<path>`; guardar screenshots como artefatos de
   revisão visual. Testes de comportamento obrigatórios ficam no nível 3;
   driver é complemento visual/E2E.
5. **E2E backend + UI fake/real:** `repodeck-server` real com GitHub mockado +
   `RemoteBackend`; cenários de erro/timeout/reconsulta.

---

## 5. Melhorias de código embutidas na reescrita

| Problema atual | Como o Rust resolve |
|---|---|
| Python dinâmico, dicionários soltos, validação espalhada | Newtypes + enums + `serde` + `Result` tipado; compilador impede campos/tipos errados |
| `updater.py` grande e regras de FS misturadas | Separação domínio/aplicação/adapters; `FsOps` injetável; funções pequenas e testáveis |
| Locks por processo e ordem manual | Locks tipados/ordenados, file lock entre processos, testes de estresse e timeout |
| I/O síncrono em event loop | Tokio + `spawn_blocking`; UI nunca bloqueia; operações canceláveis |
| Polling de progresso/log na UI | Broadcast de eventos; polling HTTP mantido só para compatibilidade |
| `GET /api/check` com efeito colateral | Caso de uso explícito de persistência; rota compatível delega; futuro endpoint POST documentado |
| `.env` com `.tmp` fixo/sem fsync | `mkstemp` + fsync arquivo/dir + rename atômico + 0600; testes de falha |
| Estado corrompido podia zerar histórico | Quarentena + `.bak` + validação de schema; migração testada com fixtures v1 |
| Zip não verificado além do TLS/commit | Manter URL pinada no SHA; adicionar limites/checagens de sanidade e registrar decisão sobre hash/assinatura (issue #9) |
| Cobertura 0 em `sni`/`tray` | `repodeck-platform` testável com traits de OS; tray D-Bus com fakes e testes de desktop entry |
| JS sem tipos, sem build | Rust + GPUI Kit; sem runtime JS; view-model puro testado; driver/testes de UI |
| Dependências e segurança | `Cargo.lock`, `cargo-deny`, `cargo-audit`, `forbid(unsafe_code)`, supply-chain no CI |
| UX de erros/indeterminados delicada | Modelo de erro tipado + `settle_by_recheck` testado no controller Rust |
| Tema/CSS manual e acessibilidade frágil | Componentes acessíveis do GPUI Kit + AccessKit + `accessibility_id` + testes de árvore |
| Empacotamento Python/venv/upstream | Binários Rust + pacotes por SO (deb/tarball, Inno Setup, app/DMG) e release automatizada |

Itens do backlog v1.1.0 (issues #4, #6, #7, #9, #10, #11, #12) entram como
critérios de design/teste da v2, em vez de ficarem pendentes no legado.

---

## 6. Workflow completo de migração

### 6.1 Estratégia de branches e releases

- `master` (v1 Python) continua recebendo apenas correções críticas/segurança e
  docs até o cutover.
- Branch de integração `rewrite/rust-gpui`; branches curtas por fase/PR
  (`rewrite/m2-state-store`, ...). Cada PR é pequeno, revisável e verde no CI.
- `release/v1.x` (criado de `v1.0.0`/`v1.0.x`) congela o Python para rollback e
  correções de segurança durante a beta.
- Tags: `v2.0.0-alpha.N` (internas), `v2.0.0-rc.N` (paridade completa/beta
  pública), `v2.0.0` (cutover). `CHANGELOG.md` e `docs/PARITY.md` atualizados
  por fase.
- PRs seguem templates existentes; PRs de rewrite devem citar IDs da matriz de
  paridade e checklist de testes; commits `tipo(escopo): resumo`.

### 6.2 Fluxo em fases (milestones e portões)

```mermaid
flowchart LR
  M0[M0 Fundação] --> M1[M1 Domínio e contratos]
  M1 --> M2[M2 Persistência e descoberta]
  M2 --> M3[M3 GitHub e motor de update]
  M3 --> M4[M4 Servidor Axum compatível]
  M4 --> M5[M5 Shell desktop e Preferências]
  M5 --> M6[M6 Biblioteca completa]
  M6 --> M7[M7 Atividade, bandeja e empacotamento]
  M7 --> M8[M8 Beta, dual-run e cutover]
```

Cada milestone só fecha com o portão de saída verde (testes + matriz +
revisão). Detalhe:

#### M0 — Fundação e spikes (1–2 dias)

- Criar branch `rewrite/rust-gpui`, atualizar rustup para estável ≥1.100,
  instalar libs Linux do GPUI Kit; validar `cargo --version`, Vulkan/Wayland.
- Spike 1: `cargo new` do `repodeck-desktop` com `gpui-kit = "=1.1.0"`, `init(cx)`,
  janela hello world, tema claro/escuro, `Input`, `Button`, `DataTable` fake;
  medir tempo de build inicial e cold start.
- Spike 2: `gpui-kit` `#[gpui_kit::test]` + feature `driver` funcionando no
  ambiente local/CI; capturar screenshot.
- Spike 3: `repodeck-server` Axum hello + middleware de host loopback + OpenAPI.
- Criar workspace, `rust-toolchain.toml`, lints, CI inicial (fmt/clippy/check),
  ADRs 0001–0006, matriz `docs/PARITY.md` inicial.
- **Portão:** CI verde; hello world GPUI renderiza e responde a input;
  decisão registrada sobre engine (padrão vs `gpui-fast`) e `rfd`.

#### M1 — Domínio, contratos e testkit (1 semana)

- `repodeck-domain`: newtypes, erros, modelos de scan/check/update/rollback/token/
  progress/auth, parsing de URL/nome/branch, regras de status/contagens.
- DTOs JSON idênticos a `core/contract.py`; fixtures golden e teste de
  snapshot OpenAPI; `repodeck-testkit` com `Clock` falso, FS em memória/falhas,
  HTTP mock do GitHub.
- Portar testes puros: `parse_github_url`, `name_to_github`, `strip_branch`,
  validações, `format`, classificação de linhas, counts/queue.
- **Portão:** nenhum DTO divergente dos snapshots v1; `cargo test` verde;
  `rustfmt`/`clippy -D warnings` limpos.

#### M2 — Persistência, settings, scanner e zipmeta (1 semana)

- `repodeck-adapters::settings`: `.env` novo+legado, validação de porta/host/
  token/remote, escrita atômica mkstemp+fsync.
- `repodeck-adapters::state`: `repos.json`, `.ghreposync/{state,config}.json`,
  migração `.alldown`, `.bak`, quarentena, symlink/limites, locks e transações.
- `repodeck-adapters::discovery`: scan, filtros de dotfiles/symlink/backup,
  `repos.json`-only, zipmeta (prefixo 64 KiB, limites, todos os formatos),
  `tried`/`suggested_repo`.
- Portar todos os testes de `test_state`, `test_settings`, `test_scanner`,
  `test_zipmeta`, `test_rename`, `test_hardening` relevantes + testes de
  propriedades de path/symlink.
- **Portão:** fixtures v1 lidas/escritas de forma compatível; falhas
  injetadas em cada passo de escrita/rename não perdem dados; cobertura ≥85%
  nos módulos.

#### M3 — GitHub client e motor de update (2 semanas)

- `repodeck-adapters::github`: reqwest/rustls, headers, cache TTL/limite, branch
  padrão/fallback, rename canônico, suggest, token status/quota, 401/403/429
  com `Retry-After`.
- `repodeck-adapters::updater`: download seguro (SSRF/DNS rebinding/redirects/limites/
  deadline/streaming/progresso), extract seguro (Zip-Slip/limites/symlinks),
  swap transacional + journal + recuperação, backups/retenção, rollback, zip
  mode, locks/serialização.
- Testes com `wiremock`/servidor próprio: sucesso, 404/422, branch com barra,
  rate limit, token inválido, timeout, rede caindo, DNS rebinding, ZIP
  corrompido/bomba, falha no meio do swap, journal pendente, concorrência.
- **Portão:** todos os testes de `test_github`, `test_updater_store`,
  `test_backup_opt`, `test_check_parallel`, `test_hangs`, `test_progress`,
  `test_security`, `test_regressions` portados/verdes; cenário de crash
  recuperado sem perda.

#### M4 — Aplicação e servidor Axum compatível (1 semana)

- `repodeck-application`: casos de uso scan/check/map/mode/backup/update/rollback/
  suggest/token/auth/log/progress; `ProgressBroadcast`; erros de domínio;
  orquestração concorrente.
- `repodeck-server`: rotas v1, middlewares local/remote/auth/headers/compressão/
  limites, `/api/health` com versão, `/openapi.json`, `/api/progress`.
- `repodeck-server` CLI com `clap`, `.env`, logging `tracing`, graceful shutdown.
- **Harness de paridade:** rodar Python v1 e Rust server com fixtures/mocks
  idênticos e diffar JSON normalizado + árvore de arquivos + backups/journal.
- **Portão:** todas as rotas verdes no contrato e nos testes de segurança;
  paridade de respostas e efeitos em disco; binário único `repodeck-server`
  roda em Linux (e compila nos outros SOs).

#### M5 — Shell desktop, tema e Preferências (1–1,5 semana)

- `repodeck-desktop`: inicialização GPUI Kit, `Root`, janela, tema claro/escuro,
  assets/fontes, i18n pt-BR, `Backend` trait + `LocalBackend` + `RemoteBackend`.
- Topbar/nav/token badge; tela Preferências completa (`Settings`, switches,
  token mascarado, salvar/remover, quota, nota); `Notification`/diálogos;
  preferências persistidas; migração de comportamento de storage.
- Testes de UI headless + view-model puro portado; accessibility ids/roles.
- **Portão:** app abre, alterna tema, salva/remove token, alterna flags
  refletindo no backend; testes `#[gpui_kit::test]` verdes; screenshot via
  driver aprovado.

#### M6 — Biblioteca completa (2 semanas)

- Tela Biblioteca: caminho + file picker + scan auto; cards/filtros/busca;
  fila "Para revisar"; `DataTable` virtualizado com células custom; ações
  checar/atualizar/reverter; lote; formulário inline + sugestões + drafts;
  confirmações; progresso/velocidade; estados vazios/loading/erro; lógica
  indeterminada (`settle_by_recheck`); atalhos E/C ; fechar com draft.
- Testes de UI + driver E2E com backend fake e depois real; paridade visual
  com `docs/STYLEGUIDE` (ajustes nativos documentados).
- **Portão:** Checklist Biblioteca 100% verde; todos os fluxos JS cobertos em
  Rust; nenhuma ação dispara sem confirmação/feedback; foco/teclado/AccessKit
  testados.

#### M7 — Atividade, bandeja, OS e empacotamento (1 semana)

- Tela Atividade (log virtualizado, refresh, polling só ativo); notificações
  de sistema opcionais.
- `repodeck-platform`: bandeja Linux/KDE (SNI/ksni) + fallback, atalho desktop,
  single-instance/foco de janela, ícone; integração com janela GPUI.
- Empacotamento: Linux `.deb`/`.tar.gz` + desktop entry/ícone; macOS `.app`/
  DMG; Windows Inno Setup/ZIP conforme `docs/packaging.md`; release workflow
  com checksums e smoke tests; documentar MSRV/deps.
- **Portão:** artefatos gerados e instalados em ambiente limpo (container/VM);
  bandeja funcional ou fallback sem travar; release workflow verde.

#### M8 — Beta, dual-run e cutover (1–2 semanas)

- Rodar `v2.0.0-rc.N` em dual-run contra uma cópia de pastas reais: Rust lê
  estado Python, executa scan/check/update/rollback em sandbox, Python lê de
  volta (compatibilidade bidirecional), comparar resultados.
- Testes de caos: kill/power-loss simulado durante swap/download, disco cheio,
  permissão negada, timeout, GitHub 429/500, token inválido, remoção de pasta,
  symlink malicioso, ZIP bomb, nomes Unicode/Windows.
- Auditoria de segurança e revisão de acessibilidade; benchmark vs v1;
  atualizar README/docs/CHANGELOG; migrar README para instalação Rust.
- Publicar `v2.0.0` (binários por SO), marcar `v1.x` como legado; manter
  `repodeck-server` compatível; remover código Python/static JS do master
  só depois do cutover (ou mover para `legacy/` por 1 release).
- **Portão final:** matriz de paridade 100%, issues #4/#6/#7/#9/#10/#11/#12
  resolvidas ou explicitamente aceitas, CI 3 SO verde, release assinado/
  checksums, rollback documentado.

### 6.3 PRs sugeridos (sequência curta)

1. `chore(rewrite): workspace Rust + toolchain + CI base + ADRs`
2. `feat(domain): tipos, erros, validação e DTOs com snapshots`
3. `feat(testkit): fakes, fixtures v1 e servidor GitHub mock`
4. `feat(state): settings/.env, state store atômico e migração .alldown`
5. `feat(discovery): scanner, zipmeta e regras de detecção`
6. `feat(github): client, cache, quota, branch e rename`
7. `feat(updater): download seguro, zip, journal, swap, backup e rollback`
8. `feat(application): casos de uso + progresso + concorrência`
9. `feat(server): Axum v1, auth remota, middlewares e OpenAPI`
10. `test(parity): harness Python x Rust + fixtures de disco`
11. `feat(desktop): shell GPUI Kit, tema, i18n e Backend trait`
12. `feat(desktop): Preferências + token + settings`
13. `feat(desktop): Biblioteca (scan/check/tabela/filtros/fila)`
14. `feat(desktop): mapa/sugestões/update/rollback/progresso`
15. `feat(desktop): Atividade + atalhos + acessibilidade`
16. `feat(platform): bandeja, single-instance, atalhos desktop`
17. `build(release): empacotamento Linux/macOS/Windows + checksums`
18. `docs: guia de migração v1 -> v2 + README final`
19. `release: v2.0.0-rc.1` / `release: v2.0.0`

### 6.4 CI/CD

**.github/workflows/ci.yml** (todo PR):

- `fmt`: `cargo fmt --all -- --check`.
- `clippy`: `cargo clippy --workspace --all-targets --all-features -- -D warnings`.
- `test`: matrix Ubuntu 24.04 / macOS 15 / Windows 2022 (ou latest),
  toolchain estável ≥1.100; Linux instala libs do GPUI Kit; roda
  `cargo nextest run --workspace` (testes de UI headless; jobs de GPU/driver
  em job separado/nightly); `cargo test --doc`.
- `contract`: snapshots OpenAPI/DTO + fixtures de compatibilidade de estado.
- `security`: `cargo deny check`, `cargo audit`, `cargo machete`, varredura
  de segredos; `cargo llvm-cov` com gate (ex.: 80–85% no workspace, 90%+ em
  domínio/aplicação/adapters críticos; UI excluída de linhas de pintura).
- `build`: `cargo build --release` por SO; smoke `repodeck-server
  --version` e launch do desktop em display virtual quando possível.
- Cache de Cargo/`sccache`; jobs paralelos; tempos monitorados.

**.github/workflows/release.yml** (tag `v2.*`):

- Build matrix nos 3 SOs; empacotar conforme `docs/packaging.md` (deb/tar.gz
  Linux, app/DMG macOS, Inno Setup/ZIP Windows); incluir ícone, fontes,
  licenças de terceiros, README; gerar SHA-256; anexar ao GitHub Release;
  opcionalmente assinar/notarizar quando houver credenciais.

**Matriz de paridade (`docs/PARITY.md`):** uma linha por comportamento da
seção 2 com colunas `v1 teste/fonte`, `Rust teste`, `status`, `PR`. Nenhum PR
fecha item sem teste correspondente.

### 6.5 Estratégia de testes em detalhe

1. **Unitários:** domínio, validação, formatação, classify/counts/fila,
   config/env, parsing de metadados.
2. **Integração de adapters:** FS real em `tempfile` + `FsOps` com injeção de
   falhas; `wiremock` para GitHub; ZIPs gerados em teste (normais, ZIP-Slip,
   symlink, zip bomb, limites, encoding).
3. **Contrato:** servidor real Axum via `tower::ServiceExt::oneshot` ou
   `reqwest` local; validar schema/OpenAPI, status, headers, JSON exato;
   caminho de erro por linha; auth/CSRF/host/remote.
4. **Paridade v1 × v2:** cenários compartilhados (JSON de entrada + respostas
   mockadas) executados nos dois; normalizar campos voláteis via `Clock`
   falso; comparar JSON, arquivos, `.bak`, journal e resultado de rollback.
5. **Crash/fault injection:** falhar antes/depois de cada rename/fsync/write;
   reiniciar e verificar recuperação; simular estado corrompido e `.bak`.
6. **Concorrência:** updates simultâneos no mesmo repo, checks paralelos,
   cancelamento de tasks, locks entre processos, limites de cache/locks.
7. **UI:** view-model puro + `#[gpui_kit::test]` + UI headless + AccessKit +
   driver screenshots/E2E; testes de teclado/foco/drafts/confirmações.
8. **Propriedades/fuzz:** `proptest` para URL/nome/branch/paths; `cargo-fuzz`
   opcional para parser de metadados/ZIP; nunca deixar path escapar da base.
9. **Performance:** benchmark de scan/check/update com fixtures grandes;
   cold start/RAM do desktop vs v1; tamanho do binário; tempo de build.

### 6.6 Cutover e rollback

- Antes do cutover: backup do estado do usuário; a primeira execução Rust
  apenas lê/migra `.alldown` → `.ghreposync` e cria `.bak`; nunca apaga
  backups existentes.
- Publicar `v2.0.0` com notas de migração claras (o que mudou: app nativo,
  servidor, bandeja, como instalar, como voltar para v1).
- Se regressão crítica: reinstalar v1 (`release/v1.x`) usando o mesmo estado
  (compatibilidade bidirecional testada) e abrir issue com dados de
  diagnóstico; `repodeck-server` Rust pode continuar como daemon headless
  se o desktop falhar.
- Após 1–2 releases estáveis da v2, remover o código Python/JS do master
  (mantendo tag/branch v1) e atualizar docs/README/CI/release.

---

## 7. Riscos e mitigação

| Risco | Impacto | Mitigação |
|---|---|---|
| GPUI Kit é relativamente novo (1.0 em 14/12/2026, 1.1 em 21/12) | API/regressões | Pin exato `=1.1.0`; wrappers próprios de componentes; lockfile; testes de UI; atualizar Kit só em PR dedicado com matriz completa |
| Requisitos de GPU/Vulkan/Wayland e Rust 1.100+ | build/execução em máquinas antigas | Documentar pré-requisitos; CI nos 3 SOs; smoke em CachyOS/Ubuntu; fallback servidor headless; mensagens de erro claras no boot |
| Bandeja não faz parte do GPUI Kit | perda de bandeja | `repodeck-platform` isolado com `ksni`/`tray-icon` + fallback headless; testar em KDE Plasma e ambientes sem watcher |
| Diferenças de rename/fsync entre Unix e Windows | perda de dados | Abstração `FsOps`, testes em tempdir, estratégia específica Windows, journal idempotente, fault injection |
| Regressão de segurança ao portar | exploit local/SSRF/zip-slip | Portar testes de segurança primeiro; revisão dedicada; `cargo audit/deny`; fuzzing; mesma ordem de validação de hosts/IPs |
| Paridade incompleta de UI/UX | funcionalidade perdida | `docs/PARITY.md` viva; testes JS portados um a um; dual-run; gate de release 100% |
| Falta de tradução pt-BR no Kit | UI misturada | `rust-i18n` + `locales/ui.yml` com overrides; teste de strings críticas |
| Escopo grande / atraso | projeto não termina | Fases verticais com gates; primeiro backend + servidor útil cedo; não implementar features novas fora da paridade/backlog aprovado |
| Web/remoto perder acesso | usuários remotos | API v1 + `RemoteBackend` nativo + `repodeck-server`; web legado congelado em v1.x até decisão futura |
| Build lento do GPUI | produtividade/CI | `sccache`, cache de Cargo, workspace enxuto, CI separado para UI/driver |

---

## 8. Critérios de aceitação da v2.0.0

- [ ] Matriz de paridade 100% (seção 2) com teste Rust para cada item.
- [ ] API v1 compatível: todas as rotas, status, headers, auth e JSON validados
      contra snapshots/fixtures; `/api/health` retorna versão `2.0.0`.
- [ ] Estado v1 compatível: `repos.json`, `.ghreposync/*`, `.alldown` legado,
      backups, journals e rollback testados em cenários de falha.
- [ ] Segurança: SSRF/DNS rebinding/redirect/Zip-Slip/symlink/traversal/token
      nunca vazado/CSRF/origem/remoto testados; `cargo-audit` e `cargo-deny`
      limpos; `forbid(unsafe_code)` nos crates próprios.
- [ ] UI GPUI Kit 1.1.0 com todas as telas, fluxos, atalhos, tema claro/escuro,
      notificações, diálogos, foco/AccessKit e i18n pt-BR testados.
- [ ] Bandeja/instância única/atalho/ícone/notificações OS funcionando ou com
      fallback documentado em Linux; builds macOS/Windows no CI.
- [ ] CI verde em Linux/macOS/Windows; formatação, clippy, testes, cobertura
      gate, audit/deny; release com checksums e artefatos instaláveis.
- [ ] Benchmarks registrados: cold start, RAM ociosa, scan/check/update com
      fixtures grandes, responsividade da UI; sem regressão relevante vs v1.
- [ ] Documentação: README de instalação/uso Rust, `docs/REWRITE-RUST-GPUI.md`
      atualizado, `docs/PARITY.md`, ADRs, guia de migração e rollback.
- [ ] Backlog v1.1.0 (#4, #6, #7, #9, #10, #11, #12) resolvido no design
      Rust ou explicitamente aceito com justificativa.

---

## 9. Primeiros passos práticos (início imediato após aprovação)

```bash
# 1. Branch de trabalho e toolchain
git switch -c rewrite/rust-gpui
rustup update stable
rustc --version   # precisa >= 1.100
cargo --version

# 2. Dependências Linux (Ubuntu-like; no CachyOS usar pacotes equivalentes)
sudo apt install -y gcc g++ clang libfontconfig-dev libwayland-dev \
  libwebkit2gtk-4.1-dev libxkbcommon-x11-dev libx11-xcb-dev libssl-dev \
  libzstd-dev libasound2-dev vulkan-validationlayers libvulkan1

# 3. Spike do GPUI Kit 1.1.0
cargo new --bin /tmp/gpui-hello && cd /tmp/gpui-hello
cargo add gpui-kit@=1.1.0
# colar o HelloWorld do docs/getting-started.md e rodar:
cargo run

# 4. Criar workspace real na raiz do repositório
# (Cargo.toml workspace + crates/repodeck-{domain,application,adapters,server,desktop,platform,testkit})

# 5. Congelar baseline v1 e gerar fixtures
.venv/bin/python -m pytest tests/ -q
node --test tests/js/*.test.mjs
# gerar snapshots de contrato/estado a partir dos cenários Python para tests/fixtures/
```

Depois disso, seguir os PRs do item 6.3, mantendo `docs/PARITY.md` e
`CHANGELOG.md` atualizados a cada merge.

---

## 10. Fontes

- GPUI Kit — site e componentes: <https://gpui-kit.com/>
- Getting Started: <https://gpui-kit.com/docs/getting-started>
- Instalação (Rust 1.100+, libs Linux/macOS/Windows): <https://gpui-kit.com/docs/installation>
- Release v1.1.0: <https://github.com/longbridge/gpui-kit/releases/tag/v1.1.0>
- Testes GPUI Kit: <https://gpui-kit.com/docs/test>
- Driver de UI: <https://gpui-kit.com/docs/driver>
- Acessibilidade (AccessKit): <https://gpui-kit.com/docs/accessibility>
- Empacotamento: <https://gpui-kit.com/docs/packaging>
- Auto-update: <https://gpui-kit.com/docs/auto-update>
- Notificações do sistema: <https://gpui-kit.com/docs/system-notification>
- i18n: <https://gpui-kit.com/docs/i18n>
- Componentes usados: <https://gpui-kit.com/component/data-table>, <https://gpui-kit.com/component/dock>, <https://gpui-kit.com/component/list>, <https://gpui-kit.com/component/settings>, <https://gpui-kit.com/component/notification>, <https://gpui-kit.com/component/progress>, <https://gpui-kit.com/component/tabs>, <https://gpui-kit.com/component/input>