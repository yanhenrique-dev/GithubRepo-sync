<p align="center">
  <img src="static/icon-180.png" width="120" alt="RepoRefresh">
</p>

<h1 align="center">RepoRefresh</h1>

<p align="center">
  <strong>Updater local de repos GitHub baixados em zip.</strong><br>
  Escaneia a pasta, detecta o dono de cada repo, checa o remoto e atualiza com backup — tudo numa página, sem build.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/status-beta-4ade80?style=flat-square" alt="beta">
  <img src="https://img.shields.io/badge/python-3.11+-3776AB?style=flat-square&logo=python&logoColor=white" alt="python">
  <img src="https://img.shields.io/badge/fastapi-0.115+-009688?style=flat-square&logo=fastapi&logoColor=white" alt="fastapi">
  <img src="https://img.shields.io/badge/frontend-vanilla_js-F7DF1E?style=flat-square&logo=javascript&logoColor=black" alt="vanilla js">
  <img src="https://img.shields.io/badge/license-MIT-8a8a91?style=flat-square" alt="MIT">
</p>

---

## O que faz

| Passo | Como |
|---|---|
| **SCAN** | Lista pastas extraídas + `.zips` da pasta base |
| **DETECTA** | Descobre `owner/repo` sozinho: convenção `owner__repo`, URL salva, ou metadados dentro do zip (`package.json`, `pyproject.toml`, `Cargo.toml`, `go.mod`, README…) |
| **SUGERE** | Sem dono? Busca candidatos na Search API do GitHub ordenados por ⭐ — um clique mapeia |
| **CHECA** | Compara o commit da branch mapeada × commit remoto (com cache de 10 min) |
| **ATUALIZA** | Baixa o archive pinado no commit verificado, troca a pasta (ou só o `.zip` no modo SÓ-ZIP) com backup `.bak` |
| **REVERTE** | Volta para o backup em um clique |

## Começo rápido

```bash
# 1. Clone e entre
git clone https://github.com/yanhenrique-dev/GithubRepo-sync.git
cd GithubRepo-sync

# 2. Ambiente
python -m venv .venv && source .venv/bin/activate
pip install -r requirements.txt pytest

# 3. Token (opcional, mas recomendado: 60 → 5000 checks/hora)
cp .env.example .env
# Crie um token só-leitura em https://github.com/settings/tokens/new
# (fine-grained: permissão "Contents: Read-only" em public repositories —
#  ou um classic token sem nenhum escopo, que já é só-leitura para conteúdo público)
# Docs: https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens
# O token fica somente nesta máquina, no .env local. Ele nunca é enviado a terceiros,
# só para api.github.com nas suas próprias checagens.
# Também dá para colar o token depois, na interface: Preferências → Conexão com o GitHub.

# 4. Rode (terminal)
uvicorn app:app --port 8000
```

Ou com ícone na bandeja (abre o navegador sozinho; fechar o ícone para o servidor):

```bash
./tray.py            # porta 8000
./tray.py 8123       # outra porta
```

Abra **http://127.0.0.1:8000**, cole a pasta dos repos — a detecção é automática.

## Atalhos da interface

- **Filtros** — Todos · Atualizar · Em dia + busca por nome; o que precisa de ação (sem vínculo ou com erro) fica na fila **Para revisar**, acima da coleção
- **Auto** — com ligado, escanear já emenda no check
- **Modo Pastas / Só-ZIP** — atualiza a pasta extraída ou troca só o `.zip`
- **Badge da API** — na topbar: `GitHub conectado · 4711/5000 requests`, `Modo sem token · 60/H` ou `Token inválido`

## API

| Método | Rota | Para quê |
|---|---|---|
| GET | `/api/health` | Verifica se servidor local está pronto |
| GET | `/api/scan?path=` | Lista itens da pasta com mapeamento |
| GET | `/api/check?path=` | Consulta a branch no GitHub e marca `behind` |
| GET | `/api/suggest?q=` | Candidatos `owner/repo` por nome |
| GET | `/api/token` | Status do token + cota (nunca expõe o token) |
| GET | `/api/log` | Últimas linhas do log |
| POST | `/api/map` | Salva `{path, name, url, branch}` |
| POST | `/api/mode` | Alterna `{path, zip_only}` |
| POST | `/api/backup` | Alterna `{path, backup}` |
| POST | `/api/update` | Atualiza `{path, name}` |
| POST | `/api/rollback` | Reverte `{path, name}` para o `.bak` |

## Estrutura

```
├── app.py            # FastAPI + rotas
├── core/
│   ├── contract.py   # contrato canônico das respostas (Pydantic) + response_model
│   ├── scanner.py    # descobre pastas/zips e resolve owner/repo
│   ├── zipmeta.py    # lê dono de dentro do zip (sem rede)
│   ├── github.py     # API do GitHub: check, suggest, cota
│   ├── updater.py    # download, troca, backup, rollback
│   └── state.py      # mapping / state / config por pasta (.alldown/)
├── static/           # front vanilla: index.html, tokens.css, components.css,
│                     #   components-optional.css (fora do crítico), shell.css,
│                     #   app.js, theme.js, contract/openapi.json
├── tests/js/         # testes do frontend (node --test, sem build)
├── docs/             # CONTRACT.md (fronteira) e demais documentos
├── tray.py           # tray app opcional (ícone na bandeja)
├── reporefresh.sh    # atalho para rodar o app
├── STYLEGUIDE.md     # sistema de design OpenCode Console replicado
├── pyproject.toml    # lint e pytest
└── requirements.txt
```

Por pasta escaneada, o mapeamento fica em `<pasta>/repos.json` e o estado em `<pasta>/.alldown/` (`state.json`, `config.json`) — o `.env` com o token nunca sai da sua máquina. `state.json` guarda SHA da pasta e do ZIP separadamente, evitando status incorreto quando ambos existem.

Ícones [MynaUI](https://mynaui.com/icons) (MIT © Praveen Juge), embutidos como SVG inline.

## Validar alterações

Execute estes comandos antes de abrir pull request:

```bash
.venv/bin/python -m pytest tests/ -q          # 173 testes (backend + contrato)
node --test tests/js/*.test.mjs                # 40 testes do frontend
node --check static/app.js
uvx --from ruff==0.16.8 ruff check app.py core tray.py tests/
uvx --from pyright==1.1.414 pyright --pythonpath .venv/bin/python app.py core tray.py
```

Cobertura medida com `pytest-cov` (baseline atual: ~83% em `core/` + `app.py`):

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

- Mantenha Uvicorn em `127.0.0.1`; não exponha esta API sem autenticação própria. `ALLDOWN_ALLOW_REMOTE=1` remove o bloqueio local e exige ALLDOWN_REMOTE_TOKEN (16+ caracteres): sem ele o servidor não sobe e todo /api/* exige o segredo (header Authorization Bearer ou login em /api/auth).
- Use branch explícita no mapeamento quando quiser fixar uma branch; sem branch, o app consulta a branch padrão do repositório. Mapeamentos criados pela interface registram `branch_explicit`; arquivos legados com `branch: "main"` continuam compatíveis com fallback automático.
- `.alldown`, arquivos de estado, backups e ZIPs têm limites de tamanho e swap transacional para evitar perda de conteúdo.

## Licença

MIT — use, quebre, melhore.
