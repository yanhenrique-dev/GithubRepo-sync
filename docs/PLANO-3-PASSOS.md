# Plano de 3 passos — RepoRefresh (AllDown)

**Data:** 2026-09-27 · **Escopo do diagnóstico:** frontend (`static/`) + configuração de serving.
**Estado do baseline no momento do plano:** 169 testes Python ✅ · 40 testes JS ✅ · `node --check` ✅

---

## Passo 1 — Entender o projeto

Objetivo: sair de "sei que é um app FastAPI" para "sei onde cada regra mora e o que
quebra se eu tocar aqui".

### 1.1 Mapa do código

| Camada | Arquivo | Responsabilidade |
|---|---|---|
| Fronteira HTTP | `app.py` | Middleware de segurança, 11 rotas, validação de entrada |
| Contrato | `core/contract.py` | Modelos Pydantic canônicos + `response_model` |
| Domínio | `core/scanner.py`, `zipmeta.py` | Descobre pastas/zips e resolve `owner/repo` sem rede |
| Rede | `core/github.py` | Check, suggest, cota, branch padrão |
| Escrita em disco | `core/updater.py` | Download, troca transacional, backup, rollback |
| Persistência | `core/state.py` | `repos.json` + `.alldown/{state,config}.json` com lock |
| Cliente | `static/app.js` (46 KB) | SPA vanilla, estado único, render por `innerHTML` |
| Estilo | `static/tokens.css` → `components.css` → `shell.css` | Design system OpenCode Console, sem build |

### 1.2 As 4 regras do projeto (que definem o que é "correto" aqui)

1. **Contrato antes da implementação.** `core/contract.py` é a autoridade. As rotas
   declaram `response_model=`, o FastAPI valida no boundary, e
   `static/contract/openapi.json` é snapshot conferido por teste. Renomear um campo
   quebra teste dos dois lados. → Ver `docs/CONTRACT.md`.
2. **A11y e contraste são obligation, não preferência.** O commit `6ccc0fa` já rodou axe
   (0 serious/critical em light+dark). Regressão de contraste é bug.
3. **O token do GitHub nunca chega ao browser.** `/api/token` devolve só
   `valid`/`remaining`/`limit`.
4. **Servidor é local-only.** `127.0.0.1` por padrão, `ALLDOWN_ALLOW_REMOTE=1` é opt-in
   explícito, mutações exigem same-origin, CSP sem `unsafe-inline`.

### 1.3 Como validar qualquer alteração (gate obrigatório)

```bash
.venv/bin/python -m pytest tests/ -q          # 169 testes
node --test tests/js/*.test.mjs                # 40 testes
node --check static/app.js
uvx --from ruff==0.16.8 ruff check app.py core tray.py tests/
uvx --from pyright==1.1.414 pyright --pythonpath .venv/bin/python app.py core tray.py
```

### 1.4 Pendências de higiene antes de começar

- `static/app.js` e `static/tokens.css` modificados, não commitados (só comentários).
- `docs/ANALISE-FRONTEND.md` não commitado e **corrompido** (ver Passo 2).
- `README.md` dizia "23 testes do frontend"; hoje são 40.

---

## Passo 2 — Analisar

Objetivo: transformar achados em lista ordenada por risco, com evidência reproduzível.

### 2.1 Insumo existente

`docs/ANALISE-FRONTEND.md` (não commitado) já contém 41 achados:
**6 alta · 14 média · 16 baixa · 5 informativo**, com cálculo WCAG e percurso de teclado.

### 2.2 O que precisa ser feito antes de confiar no documento

| # | Ação | Por quê |
|---|---|---|
| 2.1 | **Corrigir 6 linhas corrompidas** — há tokens CJK/dados inseridos no meio de frases: `na群里` (L190), `também这也 blindagem` (L359), `适度合理` (L453), `Sécurité de frontend除了` (L478), `em不想 deprec` (L545), `建议 junto` (L623) | Um diagnóstico com texto corrompido perde credibilidade e não pode ser citado como fonte |
| 2.2 | **Revalidar os 6 achados de alta contra o código atual** | Já conferi: **A1, A2, A3, A4, A5, A6 continuam todos presentes**. O documento não envelheceu |
| 2.3 | **Fechar a lacuna declarada (seção 2.4): sem navegador real** | Rodar axe/Pa11y em `light` e `dark` cobre o que análise estática não vê: ordem de foco com `backdrop-filter`, `color-mix` do scroll-thumb, `forced-colors`, `prefers-contrast: more` |
| 2.4 | **Analisar o backend** — o diagnóstico é 100% frontend | `core/updater.py` (23 KB) é o maior arquivo e o que toca o disco do usuário: nenhum achado sobre ele. Rodar ruff + pyright e revisar o swap transacional |
| 2.5 | **Reconciliar README/STYLEGUIDE com o código** | Achado M14 já mapeia 6 divergências do `STYLEGUIDE.md` |

### 2.3 Achados de alta confirmados no código (prontos para o Passo 3)

| ID | Achado | Arquivo:linha | WCAG |
|---|---|---|---|
| **A1** | Switch sem foco visível — seletor aponta para o `<span>` filho, que não é focalizável | `components.css:654` | 2.4.7 |
| **A2** | Toast não é live region; `#status` fica `hidden` fora da view Biblioteca → **nada é anunciado** | `index.html:338` | 4.1.3 |
| **A3** | `fg-success` = 3,97:1 em texto de 11px (tag "Em dia" e status-line) | `tokens.css:327` | 1.4.3 |
| **A4** | Anel de foco = 2,73:1 em `#fff`, 2,45:1 sobre `bg-contrast` | `tokens.css:315,412` | 1.4.11 |
| **A5** | `render()` apaga texto digitado no input de URL e joga o foco no `<body>` | `app.js:384` | perda de dados |
| **A6** | Atalhos `E`/`C` sem modificador e sem forma de desligar | `app.js:1228-1232` | 2.1.4 |

**Nada crítico bloqueia o uso do app.** A5 é o mais grave na prática: perda de dados
do usuário sem aviso, e o `beforeunload` que existe para proteger isso não cobre re-render.

### 2.4 Saída do Passo 2

- `docs/ANALISE-FRONTEND.md` limpo, revalidado e com resultado do axe/Pa11y na seção 2.4.
- Achados de backend em documento próprio ou nova seção.
- Priorização final: lista única, ordenada, com critério de esforço.

---

## Passo 3 — Corrigir

Objetivo: cada lote é pequeno, reversível e verificado. Nada de refactor grande
misturado com correção de bug.

### Ordem de execução

| Lote | Itens | Esforço | Por que nesta ordem |
|---|---|---|---|
| **1** | **A3** (1 linha) + **A1** (1 regra) | ~5 min | Fecha 1.4.3 e 2.4.7. Risco zero, ganho imediato |
| **2** | **A2** (1 atributo) | ~10 min | Devolve feedback assíncrono a leitor de tela, justamente em erros de operação |
| **3** | **A4** (token por tema) + **M6** (foco no viewport) | ~30 min | Fecha 1.4.11 e 2.4.7 juntos. Exige atualizar `STYLEGUIDE.md:62` junto |
| **4** | **A5** + **M8** + **M9** | ~2 h | Maior impacto de usuário. Uma mudança de estratégia (render cirúrgico por linha em vez de `innerHTML` completo) resolve os três. **Exige teste JS novo** |
| **5** | **A6**, **M1**, **M3**, **M4** | ~1 h30 | Teclado e mobile. Cada um pequeno e isolado |
| **6** | **M11** (gzip + versionamento) + **B6** (poda de CSS morto) | ~1 h | 99 KB de CSS → ~15 KB gzip |
| **7** | **M12** (CSP) + **M14** (STYLEGUIDE) + **B16** (versões de asset) | ~40 min | Documentação e headers. Sem risco, evita regressão |
| **8** | **M5**, **M7**, **M9`**, `M10` | ~1 h | Acabamentos de performance e navegação |
| **9** | `B1–B16`, `I1–I5` restantes | backlog | Higiene |

### Regras de execução

1. **Um lote = um commit.** Mensagem no padrão Conventional Commits já usado no repo.
2. **Gate do Passo 1 roda inteiro ao fim de cada lote.** Sem exceção — inclusive
   `node --check`, que pega erro de sintaxe que o `--test` não vê.
3. **Lote 4 é o único que exige teste novo.** `tests/js/render.test.mjs` já existe:
   adicionar caso "input de URL sobrevive a re-render" antes de mexer, para que a
   correção tenha o teste que a provar.
4. **A4 e A3 tocam tokens que o STYLEGUIDE documenta.** Alterar token e guia no
   mesmo commit, senão o guia volta a divergir (foi o que o M14 mediu).
5. **Lote 6 toca `app.py`.** `GZipMiddleware` é mudança de serving, não de rota:
   não afeta `response_model` nem o snapshot OpenAPI, mas rodar o `test_contract.py`
   junto é obrigatório para confirmar.
6. **Contrato:** nenhum item deste plano muda formato de resposta. Se algum lote
   precisar, para e aplica a ordem de `docs/CONTRACT.md` §"Mudando o contrato".

### Definição de pronto

- [ ] Os 6 achados de alta corrigidos e reverificados
- [ ] axe/Pa11y: 0 violações serious/critical em `light` e `dark`
- [ ] 5 comandos do gate verdes
- [ ] `README.md` e `STYLEGUIDE.md` refletindo o código
- [ ] `docs/ANALISE-FRONTEND.md` atualizado com o que foi corrigido
