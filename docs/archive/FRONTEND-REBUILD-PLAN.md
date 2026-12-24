# Plano — Reconstrução do Frontend (design do zero)

**Status:** em execução · **Branch:** `feat/frontend-rebuild` · **Data:** 2026-11-16
**Base:** checkpoint `3fe4f7e` + commit `670331d` (restauração e lançador).

---

## 1. Objetivo

Reconstruir a interface do RepoRefresh/AllDown **do zero**, com identidade visual própria,
sem framework e sem build, preservando integralmente:

1. o **contrato de dados** (`core/contract.py` é canônico — não será tocado);
2. os **44 testes `node --test`** e os **173 testes pytest**;
3. as garantias de **acessibilidade** (live region única, roving tabindex, foco/drafts, contraste AA);
4. o **orçamento de performance** (~100KB CSS+JS, GZip, CSS não-crítico separado, `renderRowInPlace`).

O job do cliente (docs/CUSTOMER.md) é **visibilidade/diagnóstico**: "saber de relance quais
cópias driftaram do upstream e por quê". A troca é consequência. O design precisa servir a
isso antes de qualquer estética.

---

## 2. Descobertas dos agentes (research/thinking)

### 2.1 Inventário do frontend atual
- `index.html` 346 linhas · `tokens.css` 469 · `components.css` 952 ·
  `components-optional.css` 383 (fora do critical path) · `shell.css` 535 ·
  `app.js` 1.703 · `theme.js` 18.
- Design system atual = replicação do **OpenCode Console** (`STYLEGUIDE.md`: "nenhum valor
  inventado"). Convenção por atributo: `data-component`, `data-slot`, `data-variant`,
  `data-size`, `data-state` — é a interface entre HTML, CSS e o markup gerado pelo JS.
- Já existem: topbar única (sidebar removida), 3 views com `[hidden]`, live region
  permanente fora das views, tabela 7 colunas, fila "Para revisar" separada, 4 switches,
  CSP `script-src 'self'` (theme.js externo por causa disso), GZip, `?v=12` unificado.
- Documentos de análise antigos (`ANALISE-FRONTEND.md`) estão marcados **obsoletos**; os
  planos (`PLANO-3-PASSOS.md`) estão realizados no código mas não reconciliados nos docs.

### 2.2 Contrato de dados (backend → frontend)
- `ScannedItem` (19 campos) + `CheckedItem` (9 campos de check, todos `default=None`).
- Campos client-only proibidos no contrato: `busy`, `suggestions`.
- O teste de drift do consumidor (`tests/js/consumer-fields.mjs`) só fiscaliza `row.*`;
  `result.*` hoje não é fiscalizado (`TOP_LEVEL_SCHEMA` existe mas não é usado).
- `behind === true/false/null` é o critério dos filtros; `!mapped || error` vai para a fila;
  `can_rollback === false` desabilita "Reverter"; `branch_explicit` controla o tag de alto
  contraste; `auto` controla a origem inferida.
- `TokenStatus` nunca expõe o token; `UpdateResponse` converte `Path`→`str`; mensagens de
  erro vêm de `detail`.

### 2.3 Contrato comportamental dos 44 testes (o que NÃO pode mudar no `app.js`)
- 18 funções **de topo declaradas com `function`** são acessadas via sandbox `vm`:
  `statusInfo, renderRow, renderReviewItem, renderEmpty, renderRowInPlace, render,
  toggleMapItem, setFilter, paintSteps, handleAction, updateAll, formatSize, formatSpeed,
  shortSha, looksLikePath, api, doUpdate` (+ `init()` ao final).
- Script clássico (sem ESM/IIFE), ids `[a-z0-9-]+`, guard de interface.
- Literais protegidos: `data-row-index`, `data-high-contrast`, `disabled`, `<code>` com
  SHA de 7/`—`, `data-variant` do status, `data-action` de check/update/rollback,
  `data-url-input` **antes** de `aria-label="URL do GitHub para …"`, tag `Erro` com
  `data-variant="danger"` e `data-component` primeiro.
- `esc()` em toda interpolação; `statusInfo` com precedência de 7 ramos; rascunhos keyed
  por `row.name` com foco e `selectionStart`; `renderRowInPlace` com fallback; lote com
  no máx. 2 renders por repo; `setBusy(true)` chama `render()` (skeleton).
- `api()` com `AbortController`, `ApiError` (`name="ApiError"`, `code=TIMEOUT|NETWORK|HTTP`,
  `indeterminate`), e `doUpdate` com **uma** reconsulta em erro indeterminado.

### 2.4 Brief de design do zero
- **Direção:** instrumento de diagnóstico silencioso (bancada, não dashboard).
- **Manter topbar** (largura é o recurso escasso; sidebar trouxe 4 achados de a11y).
- **Ordem:** topbar → page header → 4 stat cards → status-line → fila "Para revisar" →
  filtros+busca → tabela → detalhe inline. Live region e toast fora do main.
- **Paleta:** neutros frios + 1 acento azul; semânticos só em divergência. Valores AA
  medidos nos dois temas (reaproveitados do brief).
- **Tipografia:** Inter 440/530/610 ( arquivos existentes), escala 11/12/13/15/24,
  hierarquia por peso+cor, nunca por tamanho.
- **Espaçamento:** escala modular de 4px; raios 2/4/6/8/12/9999; borda = hairline
  `.5px` via `box-shadow`, nunca `border: 1px` (exceto forced-colors).
- **Anti-padrões:** sem jargão/comemoração no toast ("1,2 MB · 3,4 MB/s" → "as cópias
  estão fiéis; backup salvo em .bak"), sem framework/CDN, sem `innerHTML` cru, sem
  múltiplos `aria-live`, sem `outline:none` sem reposição, sem esvaziar `<tbody>` no loading.

---

## 3. Decisões travadas

| Decisão | Escolha | Motivo |
|---|---|---|
| Sidebar vs topbar | **Topbar** | largura para 7 colunas; risco a11y da sidebar |
| Arquitetura de arquivos | tokens → components → shell | valores / primitives / composição |
| Motor de render | manter `app.js` e seus contratos testados | 44 testes dependem de nomes literais |
| Escopo do "design do zero" | **camada visual nova** (HTML + CSS) sobre o motor testado | redesign real sem regressão funcional |
| Convenção de atributos | manter `data-component/slot/variant/size/state` | ponte HTML↔CSS↔JS |
| Tema | claro + escuro, ambos AA | gate axe 0 serious/critical |
| Contrato/OpenAPI | **intocados** | qualquer mudança exige o rito de `docs/CONTRACT.md` |

> Nota de honestidade: "design do zero" aqui significa **nova identidade e novo CSS/HTML**.
> O `app.js` é o motor comportamental (o que os testes cobrem) — foi preservado e apenas
> limpo onde não há risco. Reescrevê-lo por completo não mudaria o design e poria a perder
> 44 garantias de segurança/foco/erro indeterminado.

---

## 4. Fases de execução

| # | Fase | Arquivos | Status |
|---|---|---|---|
| 0 | Limpar git e restaurar arquivos | `.git`, `reporefresh.sh` | ✅ feito |
| 1 | Pesquisa com 4 agentes | relatórios + este plano | ✅ feito |
| 2 | Tokens do zero (paleta AA, tipografia, espaçamento, raios, movimento) | `static/tokens.css` | ✅ feito |
| 3 | Primitives do zero (button, input, switch, tag, segmented, avatar, card, toast, scroll, table, estados) | `static/components.css` | ✅ feito |
| 4 | Composição do zero (topbar, 3 views, stat cards, fila, tabela, log, preferências, responsivo, forced-colors) | `static/shell.css` | ✅ feito |
| 5 | Markup do zero (mesmos ids/atributos, sprite limpo, ordem de carga, `?v=13`) | `static/index.html` | ✅ feito |
| 6 | Limpeza do motor (ícones mortos, copy dos toasts, sem alterar contrato) | `static/app.js` | ✅ feito |
| 7 | Gate completo | — | ✅ feito (173 + 44 + ruff + pyright) |
| 8 | Commit | — | ✅ feito |

---

## 7. Resultado da execução

- **Nova identidade:** "instrumento de bancada" — neutros frios, acento azul único,
  semânticos apenas em divergência. Tokens `--ds-*` nos dois temas com os valores AA
  medidos do brief. Tipografia Inter 440/530/610, escala modular de 4px, raios
  2/4/6/8/12/9999, bordas hairline via `box-shadow`.
- **`tokens.css`** 6,3 KB · **`components.css`** 22 KB · **`shell.css`** 17,6 KB ·
  **`app.js`** 66 KB (comprimidos ~15 KB pelo GZip do servidor).
- **Design aplicado:** topbar com brand + nav + cota + Checar; 4 stat cards; linha de
  status tonal; fila "Para revisar" antes da tabela; toolbar sticky; tabela 7 colunas;
  3 empty states; skeleton; toast tonal; switches; log; preferências; responsivo
  (1024/768px) e `forced-colors`.
- **Copy traduzida para o job:** "Suas cópias estão fiéis ao upstream", "Nada foi
  alterado ainda", "agora está fiel ao upstream. Backup salvo em .bak — você pode
  reverter", "voltou ao backup. Seu estado anterior foi restaurado". Nada de
  "1,2 MB · 3,4 MB/s" na mensagem de sucesso.
- **Sprite limpo:** removidos `i-menu`, `i-chevron`, `i-plus` (resquícios da sidebar).
- **`?v=13`** único em todos os assets e fontes.
- **Verificação via HTTP:** `/`, `/api/health` e os 4 assets respondem 200.

> Não foi possível fazer captura de tela: o browser deste ambiente não está conectado
> ao desktop. A validação visual deve ser feita abrindo `http://127.0.0.1:8000`.

---

## 8. Ajustes posteriores (bandeja e etapas)

- **Etapas removidas:** "01 Localizar / 02 Comparar / 03 Trocar" saíram do `index.html`,
  do CSS e da lógica de `paintSteps()` (que agora só pinta os stat cards — o nome
  foi mantido porque os testes o chamam).
- **Ícone da bandeja:** o `pystray` não mostrava ícone nem menu no KDE Plasma porque
  o backend AppIndicator lança `ValueError` sem o typelib `AyatanaAppIndicator3` (o
  pystray só captura `ImportError`) e o backend GTK não registra item SNI. Solução:
  - `PYSTRAY_BACKEND=gtk` exportado no lançador e em `tray.py`;
  - `core/sni.py` publica um **StatusNotifierItem** via D-Bus com `IconPixmap` 32px
    e menu dbusmenu (Abrir / Reiniciar / Sair) — usado quando há
    `org.kde.StatusNotifierWatcher`;
  - PyGObject adicionado a `requirements.txt`;
  - fallback headless se nenhum backend existir (servidor segue no terminal).
- **Verificado via D-Bus:** nome `org.kde.StatusNotifierItem-<pid>-1` registrado,
  propriedades `Title`/`Status`/`Menu`/`IconPixmap` servidas e `GetLayout` devolve
  as 3 opções do menu.

---

## 9. Token configurável pela interface

- **Decisão:** colar um PAT em Preferências (não OAuth). OAuth exigiria app
  registrado, `client_secret`, callback e PKCE — burocracia desnecessária para
  uma ferramenta local.
- **Novo bloco em Preferências:** campo `type=password`, "Salvar token" e
  "Remover", com status "Conectado / Inválido / Sem token" e aviso de que o
  valor fica em `.env` nesta máquina e nunca volta ao navegador.
- **Backend:** `POST /api/token` e `DELETE /api/token` (`OkResponse`); validação
  restrita a `[A-Za-z0-9_-]` (1–255), escrita atômica de `.env` com modo 0600,
  atualização imediata de `os.environ` e invalidação dos clients HTTP/caches
  para o novo token valer sem reiniciar.
- **Segurança:** valor nunca logado nem devolvido; rota coberta pelo middleware
  local-only; `.env` symlink é recusado.
- **Snapshot OpenAPI regenerado** (rito de `docs/CONTRACT.md`); 3 testes novos
  em `tests/test_token_ui.py` com `.env` isolado em `tmp_path`.
- **Assets em `?v=14`.** Gate: 176 pytest + 44 node tests + ruff + pyright.

---

## 5. Gate de verificação (obrigatório ao final)

```bash
.venv/bin/python -m pytest tests/ -q          # 173 testes
node --test tests/js/*.test.mjs               # 44 testes
node --check static/app.js
.venv/bin/ruff check app.py core tray.py tests/
.venv/bin/pyright --pythonpath .venv/bin/python app.py core tray.py
```

Critérios adicionais: nenhum `row.<campo>` fora de `ITEM_SCHEMA ∪ {busy, suggestions}`;
`node tests/js/consumer-fields.mjs` imprime JSON puro; `git status` limpo após o commit.

---

## 6. Riscos e mitigação

| Risco | Mitigação |
|---|---|
| Novo markup perder um id usado pelo `dom` do `app.js` | manter lista exata de ids do relatório; rodar os 44 testes após cada fase |
| CSS novo não estilizar classes geradas pelo JS | manter os mesmos `data-component`/classes (`review-item`, `map-form`, `repo-actions`, `empty-row`, `quiet-row`, `rollback-hint`) |
| Contraste quebrar | usar somente os tokens medidos do brief nos dois temas |
| Versionamento de asset divergente | `?v=13` único em todos os assets |
| Toast virar jargão técnico | copy centrada no job ("suas cópias estão fiéis", backup, nenhum arquivo alterado) |
