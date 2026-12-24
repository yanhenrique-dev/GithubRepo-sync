# Arquitetura (guia rápido) — GithubRepo-sync

> Diagnóstico histórico, fontes e plano: [`archive/ARQUITETURA-RECOMENDADA.md`](archive/ARQUITETURA-RECOMENDADA.md).
> Contrato de dados: [`CONTRACT.md`](CONTRACT.md).
> Sistema de design: [`STYLEGUIDE.md`](STYLEGUIDE.md).

## Decisão

**Monolito modular, camadas finas, contrato Pydantic como única "porta" real.**
Sem Clean/Hexagonal completo, sem ES modules, sem big-bang. O app é local,
monousuário, sem banco — a arquitetura serve para facilitar mudança, não para
implementar dogmas.

## Regra da dependência

```
domain (stdlib)  ←  application (ports)  ←  infrastructure (adapters)
                          ↑
                    interface (HTTP/Pydantic)
```

`infrastructure` só é citada no composition root (`app.py`). Exceção consciente:
os casos de uso retornam os modelos de `core/contract.py` para não criar DTOs
espelhados — registrar sempre que essa exceção for estendida.

## Backend — camadas já implementadas

```
app.py                       composition root + rotas finas + única tradução de erro
core/ports.py                Protocol: RepoStore, Remote, ArtifactStore, Discovery
core/application/
  deps.py                    AppDeps — implementa as 4 portas (callables injetados)
  errors.py                  DomainError com `status` (HTTP traduz, domínio não sabe)
  check.py                   check_all() — saiu de api_check
  update.py                  update_artifact() — saiu de api_update
core/locks.py                prune_registry() — evicção compartilhada dos 3 locks
core/updater.py              StateStore (porta) + _ModuleStateStore (adaptador padrão)
core/{scanner,zipmeta,state,github,settings,contract,sni,locks}.py  inalterados
```

`update_one`, `replace_zip_file`, `update_zip_only` e `rollback_one` aceitam
`store=` opcional. O padrão delega aos globais de `updater` (`upd.save_state`),
preservando os testes antigos; `tests/test_updater_store.py` prova a injeção.

`_deps()` em `app.py` lê os globais do módulo **no momento da chamada**, então os
testes antigos (`monkeypatch.setattr(appmod, "fetch_remote", ...)` etc.) continuam
funcionando. Os novos testes em `tests/test_application.py` chamam os casos de uso
diretamente, sem FastAPI, injetando fakes via `AppDeps`.

`_raise_http()` é o único lugar que converte `DomainError`/`ValueError` em
`HTTPException` — a camada de aplicação não importa FastAPI.

## Ordem dos locks (não reordenar)

1. `_update_lock(name)` — asyncio, no HTTP (`app.py`)
2. `_lock_for(name)` — RLock, no updater
3. `state_lock(base)` — RLock, no state

Locks são **por processo**: `uvicorn --workers>1` quebra a serialização. Se isso
ocorrer, migrar para lock de arquivo (`filelock >= 3.20.1`, CVE-2025-68146).

## Fronteiras que não podem mudar sem o rito

- `core/contract.py` é a autoridade. Nunca reger `static/contract/openapi.json` à mão.
- As funções `function` de topo dos scripts clássicos são acessadas pelo `vm` dos
  testes de frontend. Nunca convertê-las em `const` arrow, IIFE ou módulo ES.
- Literais de markup (ordem dos atributos, ids, `data-*`) são contrato dos testes
  e do CSS. `data-url-input` vem **antes** de `aria-label`.
- `theme.js` é externo e bloqueante no `<head>` por causa do CSP `script-src 'self'`.

## Camadas do `app.js` (banners no arquivo)

| Camada | Conteúdo | Pode tocar DOM? |
|---|---|---|
| A | `classifyRow`, `statusInfo`, `computeCounts`, `visibleRows`, `queueRows`, formatação | não |
| B | construtores de HTML + `computeViewModel` | não |
| C | `ApiError`, `api`, `settleByRecheck`, `doScan/doCheck/doUpdate/...` | via callbacks |
| D | `dom`, toast, foco/drafts, observers, `render()` | sim |
| E | roteador hash, `ACTIONS`, confirmações | sim |

`renderUnsafe()` = captura foco/drafts → `computeViewModel()` → `applyViewModel()`.

### Split físico (estágio 7)

Três scripts clássicos, todos `defer`, carregados nesta ordem no `index.html`
**e** no `load-app.mjs` (o realm é compartilhado; `function` de topo continua
sendo propriedade do sandbox, `const` fica no escopo lexical):

1. `static/core.js` (A) — formatação, `classifyRow`, `computeCounts`, seleção.
2. `static/api.js` (C) — `ApiError`, `api`, `settleByRecheck`.
3. `static/app.js` (B + D + E) — construtores de HTML, adaptador DOM, rotas e `init()`.

`theme.js` continua primeiro e síncrono no `<head>` (CSP). `consumer-fields.mjs`
lê os três arquivos — a ordem de carga é contrato, não detalhe.

## Progresso de download

`core/progress.py` mantém um registry **volátil** por repo (`start/update/finish/fail/clear`).
`download_zip` reporta chunks via `progress_name=name`, repassado por `update_one` e
`update_zip_only`. `GET /api/progress` (`ProgressResponse`) devolve o download ativo
mais recente com `percent`; o front faz polling de 250 ms só enquanto `state.busy`,
troca a barra para `data-state="determinate"` e mostra "Baixando X de Y".
Nada é persistido — é estado de UI, não de domínio.

## Gate (toda mudança)

```bash
.venv/bin/python -m pytest tests/ -q
node --test tests/js/*.test.mjs
node tests/js/consumer-fields.mjs
for f in static/core.js static/api.js static/app.js static/theme.js; do node --check "$f"; done
.venv/bin/ruff check app.py core tray.py tests/
.venv/bin/pyright --pythonpath .venv/bin/python app.py core tray.py
```
