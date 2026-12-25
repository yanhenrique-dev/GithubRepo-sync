<p align="center">
  <img src="static/icon-180.png" width="120" alt="RepoDeck">
</p>

<h1 align="center">RepoDeck</h1>

<p align="center">
  <strong>Atualizador local de repositórios do GitHub baixados em ZIP.</strong><br>
  Escaneia a pasta, detecta o dono de cada repo, compara com o remoto e atualiza com backup e rollback — agora com app desktop nativo em Rust + GPUI Kit e servidor HTTP compatível.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/versão-2.1.0-4ade80?style=flat-square" alt="versão 2.1.0">
  <img src="https://img.shields.io/badge/rust-1.100+-dea584?style=flat-square&logo=rust&logoColor=white" alt="rust">
  <img src="https://img.shields.io/badge/GPUI_Kit-1.1.0-8b5cf6?style=flat-square" alt="gpui kit">
  <img src="https://img.shields.io/badge/license-MIT-8a8a91?style=flat-square" alt="MIT">
</p>

---

## O que faz

| Passo | Como |
|---|---|
| **SCAN** | Lista pastas extraídas + `.zips` da pasta base |
| **DETECTA** | Descobre `owner/repo` sozinho: convenção `owner__repo`, URL salva ou metadados dentro do zip (`package.json`, `pyproject.toml`, `Cargo.toml`, `go.mod`, README…) |
| **SUGERE** | Sem dono? Busca candidatos na Search API do GitHub ordenados por ⭐ — um clique mapeia |
| **CHECA** | Compara o commit da branch mapeada × commit remoto (com cache) e mostra o que está atrasado |
| **ATUALIZA** | Baixa o archive pinado no commit verificado, troca a pasta (ou só o `.zip` no modo Só-ZIP) com backup `.bak` |
| **REVERTE** | Volta para o backup em um clique |

Tudo roda localmente em `127.0.0.1`, sem banco de dados. A v2.1.0 (RepoDeck) usa
desktop nativo **Rust + GPUI Kit 1.1.0** e servidor **Axum** mantendo o contrato
HTTP v1; o frontend web/Python da v1.0.1 permanece como legado compatível
(`release/v1.x`) para rollback. A tag histórica `v2.0.0` ainda usa o nome antigo GithubRepo-sync e crates `ghs-*`; o rename RepoDeck entra na `2.1.0`.

## v2.1.0 — instalação (Rust)

Requisitos: Rust estável >= 1.100. No Linux (Ubuntu 24.04): `gcc g++ clang
libfontconfig-dev libwayland-dev libwebkit2gtk-4.1-dev libxkbcommon-x11-dev
libx11-xcb-dev libssl-dev libzstd-dev libasound2-dev vulkan-validationlayers
libvulkan1`; no macOS/Windows, toolchain Rust + dependências do sistema.

```bash
# App desktop + servidor headless
cargo build --release -p repodeck-desktop -p repodeck-server
./target/release/repodeck                 # app nativo
./target/release/repodeck-server --port 8000  # API v1 / automação
```

Pacotes prontos: [Releases do RepoDeck](https://github.com/yanhenrique-dev/RepoDeck/releases/latest)
(gerados por `packaging/linux/package.sh`, `packaging/macos/package.sh` e
`packaging/windows/package.ps1` com `SHA256SUMS.txt` pelo workflow
`.github/workflows/release.yml`). Guia de migração e rollback:
[docs/MIGRATION-v2.md](docs/MIGRATION-v2.md).

## v1 legado (Python/FastAPI) — disponível em `release/v1.x`

> A instalação Python abaixo continua funcional e 100% compatível com o estado
> em disco da v2, mas o frontend oficial a partir da 2.0.0/2.1.0 é o app nativo.

### Começo rápido (v1)

```bash
# 1. Clone e entre
git clone https://github.com/yanhenrique-dev/RepoDeck.git
cd RepoDeck

# 2. Ambiente
python -m venv .venv && source .venv/bin/activate
pip install -r requirements.txt        # terminal/web
# pip install -r requirements-tray.txt # + ícone na bandeja (Linux)

# 3. Token (opcional, mas recomendado: 60 → 5000 checks/hora)
cp .env.example .env
# Crie um token só-leitura em https://github.com/settings/tokens/new
# (fine-grained: permissão "Contents: Read-only" em public repositories —
#  ou um classic token sem nenhum escopo, que já é só-leitura para conteúdo público)
# O token fica somente nesta máquina, no .env local. Ele nunca é enviado a terceiros,
# só para api.github.com nas suas próprias checagens.
# Também dá para colar o token depois, na interface: Preferências → Conexão com o GitHub.

# 4. Rode (terminal)
uvicorn app:app --port 8000
```

Ou com ícone na bandeja (abre o navegador sozinho; fechar o ícone para o servidor):

```bash
./githubreposync.sh       # porta 8000 (launcher legado v1)
./githubreposync.sh 8123  # outra porta
```

Abra **http://127.0.0.1:8000**, cole a pasta dos repos — a detecção é automática.

### Configuração (`.env`)

| Variável | Padrão | Para quê |
|---|---|---|
| `GITHUB_TOKEN` | vazio | Token só-leitura do GitHub; eleva a cota de 60 para 5000 req/hora |
| `REPODECK_PORT` | `8000` | Porta padrão do servidor e do ícone na bandeja |
| `REPODECK_HOST` | `127.0.0.1` | Host de bind; qualquer host não-loopback exige o modo remoto |
| `REPODECK_ALLOW_REMOTE` | `0` | `1` libera acesso remoto (exige `REPODECK_REMOTE_TOKEN`) |
| `REPODECK_REMOTE_TOKEN` | vazio | Segredo (16+ caracteres, `[A-Za-z0-9_-]`) exigido em `/api/*` no modo remoto |
| `REPODECK_LOG_FILE` | vazio | Opcional: grava o log também em arquivo |

> Compatibilidade: o RepoDeck aceita `GHREPOSYNC_*`, `ALLDOWN_*` e `REPOREFRESH_PORT`
> como fallback legado; a v1 Python congelada em `release/v1.x` aceita `REPODECK_*`
> e mantém `GHREPOSYNC_*`/`ALLDOWN_*` como fallback. O diretório de estado `.ghreposync/` é preservado para
> compatibilidade bidirecional com a v1/v2.0.0.

## Atalhos da interface

- **Filtros** — Todos · Atualizar · Em dia + busca por nome; o que precisa de ação (sem vínculo ou com erro) fica na fila **Para revisar**, acima da coleção
- **Auto** — com ligado, escanear já emenda no check
- **Modo Pastas / Só-ZIP** — atualiza a pasta extraída ou troca só o `.zip`
- **Badge da API** — na topbar: `GitHub conectado · 4711/5000 requests`, `Modo sem token · 60/H` ou `Token inválido`

## API

| Método | Rota | Para quê |
|---|---|---|
| GET | `/api/health` | Verifica se o servidor local está pronto (`ok`, `service`, `version`) |
| GET | `/api/auth` | Estado da autenticação no modo remoto |
| POST | `/api/auth` | Login no modo remoto; emite cookie HttpOnly |
| GET | `/api/scan?path=` | Lista itens da pasta com mapeamento |
| GET | `/api/check?path=` | Consulta a branch no GitHub e marca `behind` |
| GET | `/api/suggest?q=` | Candidatos `owner/repo` por nome |
| GET | `/api/token` | Status do token + cota (nunca expõe o token) |
| POST | `/api/token` | Salva o token no `.env` local |
| DELETE | `/api/token` | Remove o token salvo |
| GET | `/api/progress` | Progresso do download em curso |
| GET | `/api/log` | Últimas linhas do log |
| POST | `/api/map` | Salva `{path, name, url, branch}` |
| POST | `/api/mode` | Alterna `{path, zip_only}` |
| POST | `/api/backup` | Alterna `{path, backup}` |
| POST | `/api/update` | Atualiza `{path, name}` |
| POST | `/api/rollback` | Reverte `{path, name}` para o `.bak` |

## Estrutura

```
├── crates/                 # workspace Rust (v2)
│   ├── repodeck-domain/     # modelos, validação e erros
│   ├── repodeck-application/# casos de uso, ports, progresso e log
│   ├── repodeck-adapters/   # FS, .env, state, scanner, GitHub, updater ZIP
│   ├── repodeck-platform/   # bandeja SNI e instância única
│   ├── repodeck-server/     # API HTTP v1 em Axum (binário repodeck-server)
│   └── repodeck-desktop/    # app nativo GPUI Kit (binário repodeck)
├── app.py                  # v1 legado: FastAPI, rotas grossas e middlewares
├── core/
│   ├── application/        # casos de uso (check, update), ports e erros de domínio
│   ├── contract.py         # contrato canônico das respostas (Pydantic) + response_model
│   ├── scanner.py          # descobre pastas/zips e resolve owner/repo
│   ├── zipmeta.py          # lê dono de dentro do zip (sem rede)
│   ├── github.py           # API do GitHub: check, suggest, cota e cache
│   ├── updater.py          # download, swap transacional, journal, backup e rollback
│   ├── state.py            # mapping / state / config por pasta (.ghreposync/)
│   ├── settings.py         # leitura validada do .env (novo + legado)
│   ├── locks.py            # locks por repo/pasta com bound
│   ├── progress.py         # progresso volátil de download para a UI
│   ├── ports.py            # Protocols dos colaboradores
│   └── sni.py              # ícone nativo na bandeja do KDE Plasma
├── static/                 # front vanilla: index.html, tokens.css, components.css,
│                           #   components-optional.css, shell.css, core.js, api.js,
│                           #   app.js, theme.js, contract/openapi.json, fontes e ícones
├── tests/                  # backend + contrato (pytest)
├── tests/js/               # frontend (node --test, sem build)
├── docs/
│   ├── README.md           # índice da documentação
│   ├── ARCHITECTURE.md     # arquitetura, camadas, locks e fronteiras
│   ├── CONTRACT.md         # contrato HTTP <-> frontend
│   ├── STYLEGUIDE.md       # sistema de design
│   ├── REWRITE-RUST-GPUI.md # plano de reescrita Rust + GPUI Kit 1.1.0
│   └── archive/            # planos e auditorias históricas
├── .github/workflows/ci.yml
├── tray.py                 # app opcional com ícone na bandeja (Linux)
├── githubreposync.sh       # lançador legado v1 (cria/repara .venv e abre o tray)
├── reporefresh.sh          # alias legado de compatibilidade
├── pyproject.toml          # metadados + lint (ruff) + pytest
├── requirements.txt        # runtime (API + web)
├── requirements-tray.txt   # ícone na bandeja (Linux)
└── requirements-dev.txt    # testes + lint
```

Por pasta escaneada, o mapeamento fica em `<pasta>/repos.json` e o estado em
`<pasta>/.ghreposync/` (`state.json`, `config.json`). O `.env` com o token nunca sai
da sua máquina. `state.json` guarda SHA da pasta e do ZIP separadamente, evitando
status incorreto quando ambos existem.

## Atualizando de versões antigas

A renomeação para **RepoDeck** (antes GithubRepo-sync) preserva quem já usava o app:

- estado em `.ghreposync/` é mantido compatível (e `.alldown/` legado é migrado automaticamente);
- preferências da UI: `githubreposync/ui.json` legado é lido como fallback de `repodeck/ui.json`;
- variáveis `REPODECK_*` são canônicas; `GHREPOSYNC_*`, `ALLDOWN_*` e `REPOREFRESH_PORT` continuam aceitas como fallback no Rust;
- o código/frontend Python/JS da v1 continua congelado como legado compatível (prefixo antigo `GHREPOSYNC_*`, launcher `githubreposync.sh`/`reporefresh.sh`);
- journals de troca interrompida e backups antigos continuam sendo reconhecidos.

## Validar alterações

Execute estes comandos antes de abrir pull request:

```bash
.venv/bin/python -m pytest tests/ -q          # 201 testes (backend + contrato)
node --test tests/js/*.test.mjs               # 54 testes do frontend
for f in static/core.js static/api.js static/app.js static/theme.js; do node --check "$f"; done
.venv/bin/ruff check app.py core tray.py tests/
.venv/bin/pyright --pythonpath .venv/bin/python app.py core tray.py
```

Cobertura medida com `pytest-cov`:

```bash
.venv/bin/python -m pytest tests/ -q --cov=core --cov=app --cov-report=term-missing
```

## Contrato da API

`core/contract.py` é o artefato canônico do formato das respostas. As rotas
declaram `response_model=`, então o FastAPI valida a resposta no boundary.
`static/contract/openapi.json` é o snapshot OpenAPI versionado, conferido por
teste.

Renomear ou remover um campo quebra um teste — de qualquer lado da fronteira.
Ver [docs/CONTRACT.md](docs/CONTRACT.md).

## Operação segura

- Mantenha o Uvicorn em `127.0.0.1`; não exponha esta API sem autenticação própria. `REPODECK_ALLOW_REMOTE=1` (ou `GHREPOSYNC_ALLOW_REMOTE=1` legado) remove o bloqueio local e exige `REPODECK_REMOTE_TOKEN` (16+ caracteres): sem ele o servidor não sobe e todo `/api/*` exige o segredo (header `Authorization: Bearer`, `X-RepoDeck-Token`/`X-Ghreposync-Token` ou login em `/api/auth`).
- Use branch explícita no mapeamento quando quiser fixar uma branch; sem branch, o app consulta a branch padrão do repositório. Mapeamentos criados pela interface registram `branch_explicit`; arquivos legados com `branch: "main"` continuam compatíveis com fallback automático.
- `.ghreposync`, arquivos de estado, backups e ZIPs têm limites de tamanho, escrita atômica, quarentena de estado corrompido e swap transacional com journal para recuperação após queda.

## Licença

MIT — use, quebre, melhore.

Ícones [MynaUI](https://mynaui.com/icons) (MIT © Praveen Juge), embutidos como SVG inline.
