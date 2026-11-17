# Arquitetura recomendada — RepoRefresh / AllDown

**Data:** 2026-11-16 · **Tipo:** pesquisa + auditoria (4 frentes: backend, frontend,
boas práticas externas, busca direta) · **Status:** estágios 0, 1, 2, 3, 5, 6, 7 e 8 aplicados; apenas o 4
(conversão de testes para `dependency_overrides`) foi deliberadamente pulado —
`_deps()` preservou os monkeypatches antigos sem churn. Ver `ARCHITECTURE.md`.

> Resposta curta: **a melhor arquitetura para este sistema é a atual, com costuras
> internas e documentação — não Clean Architecture completa, não ES modules, não
> big-bang.** O esforço de design deve ir para persistência atômica, lock entre
> processos e segurança de localhost, não para mais camadas.

---

## 1. Veredito

| Pergunta | Resposta |
|---|---|
| Adotar Clean/Hexagonal/Onion completos? | **Não.** São para domínio rico, múltiplos times e testabilidade regulada. Aqui o diferencial é integridade de arquivos locais, não regras de negócio complexas. |
| Reescrever o `app.js` (1,7k linhas)? | **Não.** Ele já é o motor que os 44 testes caracterizam (erro indeterminado, foco/drafts, render cirúrgico). Reescrever troca código compreendido por risco. |
| Mover para ES modules (`type=module`)? | **Não.** O CSP permite, mas o harness `vm.runInContext` dos testes não: `export` dá `SyntaxError` e declarações de módulo não viram propriedades do sandbox. |
| O que fazer então? | **Monolito modular, camadas finas, contrato Pydantic como única "porta" real, evolução por fatias com os 176 + 44 testes como rede de segurança.** |

Literatura de apoio: Fowler (*Is Design Dead?*, *YAGNI*, *Design Stamina Hypothesis*),
Feathers (*Working Effectively with Legacy Code*), Rentea (*Overengineering in
Onion/Hexagonal*), Jovanović (*When to use Clean Architecture*) e a documentação
oficial do FastAPI. Links ao final.

---

## 2. O que JÁ está bem (não mexer)

### Backend
- **Contrato canônico** em `core/contract.py`: único lugar que declara o formato;
  `response_model=` valida no boundary; snapshot `static/contract/openapi.json`
  conferido por teste; alarme de drift (`consumer-fields.mjs`) pega campo lido
  pelo `app.js` que o contrato não declara.
- **`scanner` / `updater` / `state` separados**: scan não baixa, updater não
  consulta GitHub (recebe `zipball_url`), state concentra escrita atômica
  (tmp + `fsync` + `os.replace`, 0600, rejeição de symlink).
- Error boundary por linha em `/api/check` (todo campo de check tem `default=None`).
- Três níveis de lock com bound e evicção; serialização de updates concorrentes.
- Segurança em profundidade: middleware local-only, CSP sem `unsafe-inline`,
  `_check_https_host`/`_check_resolved_host`, Zip-Slip, tetos de tamanho, `.bak`.
- DAG de imports limpo, sem ciclos; CI em Python 3.11–3.14.

### Frontend
- `ApiError` (`code=TIMEOUT|NETWORK|HTTP`, `indeterminate`) + `settleByRecheck`
  com **uma** reconsulta antes de declarar falha em operação destrutiva.
- `render()` com error boundary; `renderRowInPlace` com fallback; drafts keyed
  por `row.name` com foco e `selectionStart` restaurados; lote com ≤2 renders/repo.
- Roteador hash com allowlist e `replaceState`; live region única fora das views
  ocultas; roving tabindex; `prefers-reduced-motion` no CSS **e** no JS.
- `ACTIONS` como tabela + um único dispatcher de clique; `esc()` em toda interpolação.

**Conclusão:** 80% do código está na condição que Fowler/Feathers chamam de
pré-requisito para design evolutivo — coberto por testes. Não há base para rewrite.

---

## 3. Problemas reais encontrados

### 3.1 Backend

1. **`core/` é três camadas com o mesmo nome.** `contract.py` é interface
   (pydantic), `github.py`/`updater.py`/`sni.py` são adapters (httpx/gi), `state.py`
   é repositório — só `scanner.py`/`zipmeta.py` são lógica pura.
2. **Orquestração gorda em `api_check` (~80 linhas) e `api_update` (~65).**
   É a única dívida que compensa pagar: validação, fallback de branch, rename,
   `last_check`, locks, tradução de erro — tudo dentro da rota.
3. **Testes acoplados a globais.** ~8 arquivos fazem `monkeypatch.setattr` em
   `appmod.fetch_remote`, `gh._clients`, `upd._move_atomic`, etc. É o maior
   bloqueador prático de qualquer migração para DI.
4. **Dupla leitura de token:** `app.py` usa `os.getenv` direto em um ponto;
   `settings.github_token()` nos outros.
5. **Três locks em memória** (async por nome, RLock por nome no updater, RLock por
   base no state). Corretos para 1 worker; `uvicorn --workers>1` quebra a
   serialização — esse é o gatilho técnico mais concreto para mudar arquitetura.

### 3.2 Frontend

1. **`renderUnsafe()` concentra tudo**: seleção, cálculo, escrita de `<tbody>`/fila,
   foco, drafts e repintura do botão. É o ponto de tensão estrutural.
2. **Classificação replicada em ~7 lugares** (`countRows`, `statusInfo`,
   `isAttentionRow`, `visibleRows`, `queueRows`, `doScan`, `doCheck`, `setBusy`).
3. **Divergência observável:** `countRows` conta `behind===false` como "sincronizado"
   e `behind===true` como "atualizar" **mesmo em linhas não mapeadas**, enquanto
   `statusInfo` mostra "Sem dono" e essas linhas vão para a fila. Os números dos
   cards podem não bater com a tabela. **Corrigir é decisão de produto** (muda
   números visíveis) — documentar ou fixar com teste novo, não escondido.
4. **`setBusy(true)` chama `render()`** — toda virada de busy reconstrói a lista.
   Necessário para o skeleton, mas caro.
5. **CSS como contrato implícito:** `data-component/slot/variant/size/state` e
   classes literais emitidas pelo JS não têm teste que as proteja.

### 3.3 Segurança/robustez (onde o esforço realmente paga)

- Escrita atômica completa exige `fsync` do arquivo **e do diretório pai** após
  `os.replace`; hoje o `state.py` já faz o essencial.
- `filelock < 3.20.1` tem CVE-2025-68146 (TOCTOU com symlink). Se adicionar lock
  entre processos (servidor + bandeja), fixar `>= 3.20.1`.
- `127.0.0.1` não é automaticamente seguro: DNS rebinding burla Same-Origin.
  Defesas em camadas: allowlist de `Origin`, header customizado (força preflight),
  token por instalação no header (nunca na URL), `Sec-Fetch-Site`, bind restrito,
  CSP sem `unsafe-inline`. O projeto já tem bind + CSP + checagem de origem;
  falta formalizar o resto se o app deixar de ser estritamente local.
- Nunca expor primitivas de arquivo arbitrário; destrutivos com confirmação,
  backup por rename e idempotência (caso `vscode-arduino`, CVE-2024-43488).

---

## 4. Arquitetura-alvo (pragmática)

```
app.py                 # composition root: lifespan, middleware, DI, rotas finas
core/
  ports.py             # 3 Protocols: RepoStore, Remote, ArtifactStore  (NOVO)
  application/
    check.py           # CheckUseCase  <- corpo de api_check
    update.py          # UpdateUseCase <- corpo de api_update
  domain/
    artifacts.py       # local_sha_for/set/clear (saem de state.py)
    discovery.py       # scan_base + name_to_github (de scanner.py)
    rules.py           # validate_name, validate_branch, is_forbidden_base
  infrastructure/
    state_store.py     # load/save + locks + escrita atômica
    github_client.py   # httpx + caches + canonical
    artifact_store.py  # download/extract/swap/backup/rollback
    settings.py        # config + .env 0600
    desktop/sni.py     # bandeja (KDE SNI / pystray)
  interface/
    contract.py        # Pydantic — AUTORIDADE INALTERADA
    http/middleware.py, http/schemas.py
tray.py                # entrypoint desktop
```

**Regra da dependência:** `domain` → só stdlib; `application` → `domain` + `ports`;
`infrastructure` → implementa `ports`; `interface` → `application` + `ports`.
`infrastructure` é mencionada **apenas no composition root**.

**Exceção consciente:** os casos de uso continuam retornando os modelos Pydantic
de `contract.py`. Tecnicamente faz `application` depender de pydantic, mas evita
DTOs espelhados e mantém uma única fonte de verdade. Registrar no `ARCHITECTURE.md`.

**DI sem biblioteca:** `lifespan` instancia as portas em `app.state`; rotas recebem
via `Depends(get_services)`; testes usam `app.dependency_overrides` em vez de
monkeypatch. Nenhum container, nenhum `dependency-injector`.

### Frontend — costuras sem mudar o modelo de execução

Manter **script clássico + escopo global compartilhado**. As 18 funções testadas
continuam como `function` de topo, carregadas no mesmo realm, na mesma ordem do HTML.

Camadas internas (banner de seção no próprio arquivo, antes de qualquer split):
- **A — núcleo puro:** formatação + classificação + seleção (`formatSize`,
  `statusInfo`, `countRows`, `visibleRows`, `queueRows` parametrizados por
  `(rows, filter, query)` com defaults lendo `state`).
- **B — view model:** `computeViewModel(state)` e os construtores de string.
- **C — aplicação/API:** `ApiError`, `api`, `settleByRecheck`, `doScan/doCheck/...`
- **D — adaptador DOM:** `dom`, toast, foco/drafts, observers, `render()` orquestrador.
- **E — router + ações:** hash, `ACTIONS`, confirmações.

Split físico opcional (só AFTER as costuras verdes): `theme.js` → `core.js` →
`api.js` → `render.js` → `app.js`, todos `defer`, `init()` por último. Exige
atualizar **no mesmo commit**: `index.html`, `load-app.mjs`, `consumer-fields.mjs`,
CI (`node --check static/*.js`) e `?v=`.

---

## 5. O que NÃO fazer

1. Não criar UseCase para `/api/mode`, `/api/backup`, `/api/map`, `/api/token`,
   `/api/log`, `/api/health`, `/api/suggest` — são 3–8 linhas de proxy/CRUD.
2. Não criar interfaces com implementação única, nem biblioteca de DI.
3. Não separar `scanner.py` de `zipmeta.py`.
4. Não criar entidades ricas/ORM para 3 JSONs `dict[str, dict]`.
5. Não fragmentar `updater.py` agora — é coeso em "transação de artefato".
6. Não unificar os 3 locks num `LockManager` — semânticas diferentes, risco de deadlock.
7. Não reescrever `app.js`, nem a camada visual já reconstruída em `?v=14`.
8. Não adotar ES modules (o `vm` dos 44 testes quebra).
9. Não mexer em `core/contract.py` nem regerar snapshot OpenAPI à mão.
10. Não confundir YAGNI: refatorar para aumentar maleabilidade **não** é especulação;
    pular lock, escrita atômica, CSP ou testes é.

---

## 6. Plano de migração (incremental, cada etapa = 1 commit + gate)

Gate de cada etapa:
```
.venv/bin/python -m pytest tests/ -q        # 176
node --test tests/js/*.test.mjs             # 44
node tests/js/consumer-fields.mjs
node --check static/app.js
.venv/bin/ruff check app.py core tray.py tests/
.venv/bin/pyright --pythonpath .venv/bin/python app.py core tray.py
```

| # | Etapa | Risco | Critério |
|---|---|---|---|
| 0 | Baseline + `docs/ARCHITECTURE.md` de 1 página + teste AST proibindo `domain` importar `fastapi`/`httpx` | nulo | gate verde, nada de runtime mudou |
| 1 | Costuras internas no JS (banners A–E, `countRows/visibleRows/queueRows` parametrizados, separar `computeCounts` de `paintCounts`) | baixo | 44 testes verdes, markup idêntico |
| 2 | Decidir e corrigir a divergência dos contadores (com teste novo) | médio (muda números) | produto aprova; cards = tabela |
| 3 | `core/ports.py` com os 3 `Protocol`s; adapters atuais passam a implementá-los por classes finas que delegam | baixo | nenhuma chamada muda |
| 4 | DI em `api_scan`/`api_check` via `app.state` + `Depends`; converter testes um arquivo por commit, começando por `conftest.py` | médio | primeiro teste novo com `dependency_overrides` |
| 5 | Extrair `CheckUseCase` e `UpdateUseCase`, mantendo nomes/constantes re-exportados em `app.py` | médio | atenção a `test_check_com_erro_por_linha...` e `test_update_real...` |
| 6 | Tirar escrita de `state` de `updater.py` (começar por `rollback_one`) | médio-alto | `test_hardening` + `test_regressions` inteiros |
| 7 | (Opcional) Split físico do JS em 5 scripts clássicos, com harness/CI em lockstep | médio | ordem de carga idêntica; `?v=15` |
| 8 | Limpeza: `app.py` usar `settings.github_token()`, centralizar tradução de erro, extrair helper de evicção de locks | baixo | diff mínimo |

**Pular a reorganização física do backend** (estágio "mover arquivos") a menos que
haja ganho real de navegação — path não é arquitetura e o diff é grande sem ganho funcional.

---

## 7. Critérios de decisão (quando mudar de ideia)

**Manter como está:** app permanece monousuário/local; < 5 rotas novas/ano; ninguém
precisa chamar check/update fora do FastAPI; dores são pontuais. ✅ *É o caso hoje.*

**Refatorar leve:** 2+ pessoas mantendo; 2+ consumidores da lógica (web + tray +
script); vontade de testar check/update sem subir FastAPI; mudanças frequentes em
`state.py`/`updater.py` exigindo editar 4 arquivos.

**Reescrever camadas:** `uvicorn --workers>1` (locks em memória não serializam),
migração para SQLite com ACID, app deixa de ser local, ou contrato com múltiplos
consumidores versionáveis. Mesmo assim: **por camada, nunca o todo**, e cada
camada reescrita continua passando os 176 testes antes da próxima.

---

## 8. Fontes

- https://fastapi.tiangolo.com/tutorial/bigger-applications
- https://github.com/zhanymkanov/fastapi-best-practices
- https://auth0.com/blog/fastapi-best-practices/
- https://milanjovanovic.tech/blog/clean-architecture-vs-onion-vs-hexagonal
- https://milanjovanovic.tech/blog/when-to-use-clean-architecture
- https://victorrentea.ro/blog/overengineering-in-onion-hexagonal-architectures
- https://threedots.tech/episode/is-clean-architecture-overengineering
- https://developer.mozilla.org/en-US/docs/Web/JavaScript/Guide/Modules
- https://v8.dev/features/modules
- https://www.martinfowler.com/articles/designDead.html
- https://martinfowler.com/bliki/DesignStaminaHypothesis.html
- https://martinfowler.com/bliki/Yagni.html
- https://understandlegacycode.com/blog/key-points-of-working-effectively-with-legacy-code
- https://python-atomicwrites.readthedocs.io
- https://nvd.nist.gov/vuln/detail/CVE-2025-68146
- https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html
- https://web.dev/articles/csp
