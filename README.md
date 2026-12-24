<p align="center">
  <img src="static/icon-180.png" width="120" alt="GithubRepo-sync">
</p>

<h1 align="center">GithubRepo-sync</h1>

<p align="center">
  <strong>Atualizador local de repositórios do GitHub baixados em ZIP.</strong><br>
  Escaneia a pasta, detecta o dono de cada repo, compara com o remoto e atualiza com backup e rollback — tudo em uma página, sem build.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/versão-1.0.0-4ade80?style=flat-square" alt="versão 1.0.0">
  <img src="https://img.shields.io/badge/python-3.11+-3776AB?style=flat-square&logo=python&logoColor=white" alt="python">
  <img src="https://img.shields.io/badge/fastapi-0.141+-009688?style=flat-square&logo=fastapi&logoColor=white" alt="fastapi">
  <img src="https://img.shields.io/badge/frontend-vanilla_js-F7DF1E?style=flat-square&logo=javascript&logoColor=black" alt="vanilla js">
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

Tudo roda em `127.0.0.1`, com FastAPI + JavaScript puro, sem etapa de build e sem banco de dados.

## Começo rápido

```bash
# 1. Clone e entre
git clone https://github.com/yanhenrique-dev/GithubRepo-sync.git
cd GithubRepo-sync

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
./githubreposync.sh       # porta 8000
./githubreposync.sh 8123  # outra porta
```

Abra **http://127.0.0.1:8000**, cole a pasta dos repos — a detecção é automática.

### Configuração (`.env`)

| Variável | Padrão | Para quê |
|---|---|---|
| `GITHUB_TOKEN` | vazio | Token só-leitura do GitHub; eleva a cota de 60 para 5000 req/hora |
| `GHREPOSYNC_PORT` | `8000` | Porta padrão do servidor e do ícone na bandeja |
| `GHREPOSYNC_HOST` | `127.0.0.1` | Host de bind; qualquer host não-loopback exige o modo remoto |
| `GHREPOSYNC_ALLOW_REMOTE` | `0` | `1` libera acesso remoto (exige `GHREPOSYNC_REMOTE_TOKEN`) |
| `GHREPOSYNC_REMOTE_TOKEN` | vazio | Segredo (16+ caracteres, `[A-Za-z0-9_-]`) exigido em `/api/*` no modo remoto |
| `GHREPOSYNC_LOG_FILE` | vazio | Opcional: grava o log também em arquivo |

> Compatibilidade: as variáveis legadas `ALLDOWN_*` e `REPOREFRESH_PORT` continuam
> aceitas como fallback quando a variável nova não está definida.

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
├── app.py                  # FastAPI: composition root, rotas finas e middlewares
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
├── githubreposync.sh       # lançador auto-reparável (cria/repara .venv e abre o tray)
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

A renomeação para **GithubRepo-sync** preserva quem já usava o app:

- pastas de estado `.alldown/` são migradas automaticamente para `.ghreposync/`;
- preferências do navegador (`alldown.*`) são lidas uma vez e migradas para `ghreposync.*`;
- variáveis `ALLDOWN_*` / `REPOREFRESH_PORT` continuam funcionando como fallback;
- o lançador `reporefresh.sh` redireciona para `githubreposync.sh` e o atalho antigo da bandeja é substituído;
- journals de troca interrompida e backups antigos continuam sendo reconhecidos.

## Validar alterações

Execute estes comandos antes de abrir pull request:

```bash
.venv/bin/python -m pytest tests/ -q          # 194 testes (backend + contrato)
node --test tests/js/*.test.mjs               # 51 testes do frontend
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

- Mantenha o Uvicorn em `127.0.0.1`; não exponha esta API sem autenticação própria. `GHREPOSYNC_ALLOW_REMOTE=1` remove o bloqueio local e exige `GHREPOSYNC_REMOTE_TOKEN` (16+ caracteres): sem ele o servidor não sobe e todo `/api/*` exige o segredo (header `Authorization: Bearer`, `X-Ghreposync-Token` ou login em `/api/auth`).
- Use branch explícita no mapeamento quando quiser fixar uma branch; sem branch, o app consulta a branch padrão do repositório. Mapeamentos criados pela interface registram `branch_explicit`; arquivos legados com `branch: "main"` continuam compatíveis com fallback automático.
- `.ghreposync`, arquivos de estado, backups e ZIPs têm limites de tamanho, escrita atômica, quarentena de estado corrompido e swap transacional com journal para recuperação após queda.

## Licença

MIT — use, quebre, melhore.

Ícones [MynaUI](https://mynaui.com/icons) (MIT © Praveen Juge), embutidos como SVG inline.
