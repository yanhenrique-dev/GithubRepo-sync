# Análise de frontend — RepoRefresh (AllDown)

> **Status: obsoleto (2026-11-03).** Este documento descreve o layout antigo com
> sidebar off-canvas (`.sidebar`, `.mobile-scrim`, `.topbar__menu`), que não
> existe mais no markup atual: a navegação vive na topbar. Quase todos os
> achados (A1–A6, M1–M13, B1–B16) foram corrigidos no código; os comentários
> `B4`, `B5`, `M1`, `M7`, `I5` e afins em `static/app.js` referenciam as
> mesmas IDs. Mantido apenas como histórico. Para o estado atual, veja o
> código em `static/` e o `STYLEGUIDE.md`.

**Escopo lido:** `static/index.html`, `static/app.js`, `static/theme.js`, `static/tokens.css`,
`static/components.css`, `static/shell.css`.
**Lido como contexto (não editado):** `STYLEGUIDE.md`, `app.py` (CSP e headers), `docs/CONTRACT.md`.
**Natureza:** diagnóstico apenas. Nenhum arquivo de código foi modificado.
**Data:** 2026-09-27 · Escopo do app: servidor local (`127.0.0.1`), SPA vanilla sem build, sem framework.

## Sumário

| Severidade | Qtd. | IDs |
|---|---|---|
| Alta | 6 | A1–A6 |
| Média | 14 | M1–M14 |
| Baixa | 16 | B1–B16 |
| Informativo | 5 | I1–I5 |

Verificações obrigatóriasexecute: **contraste** (seção 2, tabela medida com cálculo WCAG 2.x) e
**teclado** (seção 3, percurso passo a passo). Nenhum achado crítico bloqueia o uso do app; os
achados de alta severidade afetam CONF-2.1 (teclado), CONF-1.4.3 (contraste de texto),
CONF-1.4.11 (contraste de não-texto) e CONF-2.1.4 (atalhos de tecla única).

Tamanho dos assets (medido):

| Arquivo | raw | gzip | brotli |
|---|---|---|---|
| `app.js` | 46.942 B | 12.773 B | 11.304 B |
| `components.css` | 58.440 B | 7.312 B | 6.275 B |
| `shell.css` | 21.869 B | 3.854 B | 3.330 B |
| `tokens.css` | 18.968 B | 3.751 B | 3.049 B |
| `theme.js` | 662 B | 413 B | 348 B |
| fontes Inter (3) | 72.388 B | — | — (já comprimidas) |

`node --check static/app.js` e `node --check static/theme.js`: ambos OK.

---

## 1. Achados por severidade

### Alta

#### A1 — Switch de Preferências não tem indicador de foco visível
**Arquivo:** `static/components.css:654`

```css
[data-component="switch"] [data-slot="switch-control"]:focus-visible { outline: 2px solid … }
```

O elemento focalizável é o `<button data-component="switch" id="btn-auto">`
(`static/index.html:288`, `301`, `314`). O seletor aponta para o `<span data-slot="switch-control">`
filho, que **não é focalizável** e portanto nunca casa `:focus-visible`. Consequência: os três
switches (Detecção automática, Modo de atualização, Backup) **não têm nenhum indicador de foco** —
falha WCAG 2.4.7 (Focus Visible, nível AA). Todos os outros primitives do sistema acertam
(`components.css:101, 148, 275, 407, 593, 759` e `shell.css:74, 123, 151, 399`); o switch é o
único com o seletor no nível errado.

**Sugestão:** mover a regra para o botão, preservando o deslocamento do outline:
```css
[data-component="switch"]:is(:focus-visible, [data-state="focus"]):not([data-disabled], [data-readonly]) {
  outline: 2px solid var(--v2-border-border-focus);
  outline-offset: 2.5px;
  border-radius: var(--v2-radius-pill);
}
```

#### A2 — Toast não é uma live region: o feedback assíncrono mais importante não é anunciado
**Arquivo:** `static/index.html:338`, `static/app.js:492-514`

```html
<div data-component="toast-region-v2" id="toast-region" role="region" aria-label="Notificações"></div>
```

`role="region"` apenas cria uma landmark; **não** anuncia. Um live region precisa existir
*antes* do conteúdo ser inserido, e nada aqui faz isso. O único live region da aplicação é
`#status` (`index.html:190`, `role="status"`), que está dentro de `#library-view` — e
`setView()` faz `dom.libraryView.hidden = true` (`app.js:424`). Ou seja: **em Atividade e
Preferências nenhuma mensagem é anunciada**. O caso mais grave é o switch de Preferências
(`app.js:1136-1159`): ele chama `say(msg, "info", true)` → o toast aparece e nada é lido.
Falha WCAG 4.1.3 (Status Messages, nível AA) — e aqui afeta mensagens de falha e de
confirmção de operações destrutivas.

**Sugestão:** tornar a região viva e mover o foco de forma previsível:
```html
<div … id="toast-region" role="region" aria-label="Notificações" aria-live="polite" aria-relevant="additions text"></div>
```
e, alternativamente (melhor ainda), manter `#status` como live region permanente **fora** das
`<section class="page" hidden>` (por exemplo, no topo de `main`), para que exista uma
região viva em qualquer view.

#### A3 — Contraste insuficiente no estado "sucesso" (light): 3,97:1 para texto de 11–13px
**Arquivos:** `static/tokens.css:327`, `static/components.css:703`, `static/shell.css:335`

`--v2-state-fg-success: var(--v2-green-800)` = `#198b43` sobre `--v2-state-bg-success`
= `#e7f9ea` → **3,97:1**. Usado em texto pequeno:

- `components.css:703` — `tag[data-variant="success"]`, 11px/530: é a tag **"Em dia"**, o estado
  mais frequente da tabela (`app.js:146`).
- `shell.css:335` — `.status-line[data-tone="success"]`, 13px: mensagens como
  "Check concluído: nada pendente." e "N repositórios atualizados.".

Ambos falham WCAG 1.4.3 (4,5:1). O tema dark está correto (`#6bd586` sobre `#14361d` = 7,29:1).
O caso do warning já foi corrigido da mesma forma (`tokens.css:330-331`, yellow-1100) — o
success ficou para trás.

**Sugestão:** `static/tokens.css:327` → `--v2-state-fg-success: var(--v2-green-900);`
(`#1d783c` = **5,03:1** sobre `#e7f9ea`, 5,29:1 sobre layer-01) ou `green-1000` `#196130`
(6,85:1). Manter o comentário no mesmo formato do já existente para `fg-warning`.

#### A4 — Anel de foco não atinge 3:1 (WCAG 1.4.11) em nenhuma superfície clara
**Arquivos:** `static/tokens.css:315` e `412` (token), consumido em 11 regras de foco

`--v2-border-border-focus: var(--v2-blue-500)` = `#7698fd`:

| Fundo | Razão | Exigência |
|---|---|---|
| `#ffffff` (bg-base light) | **2,73:1** | 3:1 (não-texto) |
| `#fafafa` (layer-01 light) | **2,62:1** | 3:1 |
| `#f2f2f2` (layer-02 light) | 2,54:1 | 3:1 |
| `#5c5c5c` (bg-contrast dark) | **2,45:1** | 3:1 |
| `#161616` / `#242424` (dark) | 6,62 / 5,68:1 | ok |

Afeta **todos** os anéis: `button-v2` (`components.css:148`), `icon-button-v2` (`275`),
`text-input-v2` via `:focus-within` (`333`), `switch` (`654`), `segmented-control-v2` (`759`),
`skip-link` (`101`) e os botões de shell (`shell.css:74, 123, 151, 399`). O caso mais
delicado é o anel sobre o próprio `bg-contrast` (#5c5c5c no dark, botão `contrast`): 2,45:1.
Não há `outline-color` alternativo em nenhum lugar. Este é o único token do sistema cuja
contrapartida de acessibilidade não foi verificada por ninguém (faint e fg-warning foram).

**Sugestão (duas opções):**
1. Split por tema: `--v2-border-border-focus: var(--v2-blue-700)` no light
   (`#3250df` = 6,27:1 em `#fff`, 6,01:1 em `#fafafa`) e `--v2-blue-300` (`#c3d4fd` = 4,51:1)
   no dark, para não perder contraste sobre `bg-contrast`. Atualizar `STYLEGUIDE.md:62`.
2. Manter `#7698fd` e usar anel duplo (`outline: 2px solid var(--v2-text-text-base)` com
   `box-shadow: 0 0 0 2px …` na cor de foco), guaranteeing ≥3:1 contra qualquer fundo.

#### A5 — `render()` destrói texto digitado e foco em execução
**Arquivo:** `static/app.js:356-388` (render), `350-354` (`restoreRepoFocus`)

`dom.repoList.innerHTML = html` (linha 384) recria o `<tbody>` inteiro a cada render.
`restoreRepoFocus()` só restaura o foco de botões com `data-action` + `data-index` — **não**
dos inputs `[data-url-input]` do formulário de mapeamento (`app.js:240-246`). Resultado:

1. O usuário digita a URL do GitHub em `renderMapForm`; qualquer evento que dispare `render()`
   — digitar na busca (debounce de 150ms, `app.js:1111`), trocar filtro (`443`), `setBusy`
   (`527`), `refreshLog` não, mas `updateAll`/`doUpdate` sim — **apaga o campo e perde o foco**
   (o foco vai para `<body>`, então a navegação por Tab recomeça do topo).
2. O `beforeunload` (`app.js:1203-1211`) que existe justamente para avisar "você tem texto não
   salvo" só cobre o unload, não o re-render — a proteção não cobre o caso real.

É o achado funcional mais grave do arquivo: perda de dados do usuário sem aviso.

**Sugestão:** antes do `innerHTML`, capturar `{ action, index, urlValue, selectionStart }`
de todos os `[data-url-input]` com valor, e depois do render reescrever o valor e restaurar
`selectionStart`/`selectionEnd`; alternativamente isolar o formulário de mapeamento em um
container estável (estado por linha em vez de HTML bruto) ou aplicar *morphing* por linha.
Preferir a segunda: elimina a classe inteira do problema.

#### A6 — Atalhos de tecla única sem forma de desativar
**Arquivo:** `static/app.js:1213-1236`; documentação apenas em `title` (`index.html:121, 126`)

```js
if (key === "e") { event.preventDefault(); doScan(); }
if (key === "c") { event.preventDefault(); doCheck(); }
```

Um `keydown` global sem modificador dispara `doScan()` (que pode apagar e substituir diretórios
locais, com backup) e `doCheck()`. A guarda correta existe (`INPUT`/`TEXTAREA`/`SELECT` e
`metaKey|ctrlKey|altKey`, linhas 1224-1226), mas:
- **não há como desligar nem remapear** → falha WCAG 2.1.4 (Character Key Shortcuts, nível A);
- a única pista de descoberta é o `title` de dois botões — o teclado inteiro é afetado, não
  só aquele botão;
- `event.repeat` não é filtrado: segurar "E" repete `doScan()` (protegido por `state.busy`,
  mas dispara o foco/erro de "pasta em serviço" várias vezes);
- o cursor em um elemento não-`input` (por exemplo o `<pre id="log">`, que é focalizável com
  `tabindex="0"` em `index.html:268`) não impede nada.

**Sugestão:** (a) exigir modificador (`event.ctrlKey || event.metaKey`) para `E`/`C`; e/ou
(b) adicionar um switch "Atalhos de teclado" em Preferências, persistido, com
`state.shortcuts` na guarda; e (c) acrescentar `if (event.repeat) return;`.

---

### Média

#### M1 — `role="radiogroup"` com 5 tab stops em vez de um (roving tabindex)
**Arquivos:** `static/index.html:219-225`, `static/app.js:1122-1131`

Os cinco botões-filtro têm `role="radio"` dentro de `role="radiogroup"`, e o teclado implementa
apenas a navegação por `ArrowLeft`/`ArrowRight` (`app.js:1122-1131`). O que falta é o padrão
completo: os cinco são focáveis por Tab, quando o APG exige **um único** tab stop no grupo
(radio 0 marcado como tabbable, os demais `tabindex="-1"`) e suporte a `Home`/`End`.
Também não há `Home`/`End` nem retorno do foco. Como o `render()` (linha 369) reescreve
`aria-checked` a cada render, um `tabindex` dinâmico pode ser mantido ali sem custo.
Alternativa aceitável: trocar por `aria-pressed` em `role="group"`, que dispensa roving tabindex.

#### M2 — `aria-live` em elemento interativo
**Arquivo:** `static/index.html:75`

O botão `.connection-card` tem `aria-live="polite"`. Um live region sobre um elemento
focalizável é comportamento indefinido: como o botão recebe foco durante a navegação, o leitor
pode anunciar o conteúdo no foco em vez de no momento da mudança (duplicando) ou suprimir.
Há ainda três live regions concorrentes (`#status` `role=status`, `#sync-state`
`aria-live=polite` em `index.html:116`, e os `<span data-component="tag" aria-live="polite">`
das três tags de switch em `index.html:291, 304, 317`) — em toda operação o leitor de tela
interrompe-se várias vezes.

**Sugestão:** remover `aria-live` de `.connection-card` e mover a anúncio para um
`<span class="sr-only" aria-live="polite">` dentro dele; fundir as tags de switch em uma única
região viva `aria-atomic="true"`; e adicionar `aria-atomic="true"` em `#sync-state` para evitar
anúncios parciais ("processando" → "pronto").

#### M3 — Erro de validação do caminho não é anunciado
**Arquivos:** `static/index.html:176, 168`, `static/app.js:471-483, 1170-1175`

`#path-error` é um `<p hidden>` referenciado por `aria-describedby` do input, mas **não** é live
region. `setPathError()` o torna visível depois do evento; um leitor de tela que esteja com
foco no input recebe `aria-invalid="true"` (bom) mas só lê a mensagem ao tabular de novo.
Pior: `dom.pathInput.addEventListener("blur")` (`app.js:1170`) dispara o erro **quando o foco já
saiu** do campo, ou seja, o caso principal é justamente o que não é anunciado.

**Sugestão:** `<p class="field-error" id="path-error" role="alert" hidden></p>` (ou
`aria-live="assertive"`), e mover a validação para `input`/`submit` em vez de `blur`.

#### M4 — Sidebar off-canvas: sem foco, sem retorno, e o gatilho fica atrás do scrim
**Arquivos:** `static/app.js:942-960`, `static/shell.css:183-194` e `199-211`

`toggleSidebar()`/`closeSidebar()` alternam `data-open` e `syncSidebarAccessibility()`
(`935-940`, que aplica `inert` corretamente quando fechada no mobile — bom), mas:
- **não move o foco** para dentro do menu ao abrir, nem o devolve ao `.topbar__menu` ao fechar;
- **não há focus trap** nem `role="dialog"`/`aria-modal` no drawer (o STYLEGUIDE prevê
  `drawer` e `dialog-v2` com painel focalizável, `components.css:998-1012, 1024-1039` — o
  componente existe e não é usado);
- `.mobile-scrim` tem `z-index: 40` (`shell.css:186`) e `.topbar` `z-index: 20`
  (`shell.css:202`): **com o menu aberto, o botão de fechar fica atrás do scrim** — o anel de
  foco do elemento focado fica coberto pelo overlay;
- o scrim é `<button tabindex="-1">` (`index.html:101`), inalcançável por teclado, então o
  fechar por clique no scrim é exclusivo de ponteiro (Escape funciona, `app.js:1221`);
- `data-open="true"` persiste ao rotacionar/resize para desktop e voltar: ao voltar para mobile
  o menu aparece aberto cobrindo o conteúdo.

**Sugestão:** ao abrir, `sidebar.querySelector("button")?.focus()`; ao fechar, focar
`.topbar__menu`; usar `role="dialog" aria-modal="true"` + trap de Tab reaproveitando
`components.css`; baixar `.topbar` para `z-index: 45` (ou scrim para `z-index: 19`) para que o
gatilho fique acima; resetar `data-open` em `syncSidebarAccessibility()`.

#### M5 — Rolagem horizontal da tabela só por mouse
**Arquivos:** `static/index.html:230`, `static/shell.css:381`

```css
.table-scroll { max-width: 100%; overflow-x: auto; }
```

O container é rolável, mas **não é focalizável** (sem `tabindex`), então quem usa teclado não
consegue rolar horizontalmente a tabela de 7 colunas — falha WCAG 2.1.1 (Keyboard, nível A).
O app já resolve isso corretamente em outros dois pontos (`#page-shell__inner` com `tabindex="0"`,
`index.html:138`; e `<pre id="log" tabindex="0">`, `index.html:268`), o que torna a omissão
mais evidente. Note ainda que `[data-slot=scroll-view-viewport]` tem `outline: none`
(`components.css:1134`) — ver M6.

**Sugestão:** `<div class="table-scroll" tabindex="0" role="region" aria-label="Tabela de repositórios (rolagem horizontal)">`
+ `outline: 2px solid var(--v2-border-border-focus); outline-offset: -2px` no `:focus-visible`
(vide A4 para a cor).

#### M6 — Região de scroll focalizável sem indicador de foco
**Arquivos:** `static/index.html:138`, `static/components.css:1128-1136`

`[data-slot="scroll-view-viewport"]` tem `tabindex="0"` no HTML (tecnicamente correto: região
rolável focalizável) mas `outline: none` na linha 1134 e **nenhuma** regra de `:focus-visible`
para o slot. Um elemento focalizável sem indicador visível viola 2.4.7. (O mesmo vale para
`[data-component="menu-v2-item"]`, `outline: none` em `components.css:1101` sem substituto —
componente hoje não usado, mas quebrado por construção.)

**Sugestão:** adicionar
```css
[data-component="scroll-view"] [data-slot="scroll-view-viewport"]:focus-visible {
  outline: 2px solid var(--v2-border-border-focus); outline-offset: -2px;
}
```

#### M7 — `initScrollThumb()` força layout em toda mutação, sem rAF
**Arquivo:** `static/app.js:968-993`

`sync()` lê `scrollTop/scrollHeight/clientHeight` e escreve `style.height`/`style.transform`.
É ligado a três fontes: `scroll` (não com throttle, `989`), `ResizeObserver` (`990`) e
`MutationObserver` com `childList+subtree` no viewport (`991`) — ou seja, **todo** `render()`
dispara `sync()` com leitura de layout forçada logo após o `innerHTML` (layout thrash). Com
`render()` a cada ~150ms durante a busca, é o gargalo mais provável do scroll da tabela.
Dois itens adicionais: o `MutationObserver` é o único ponto que descobre mudança de altura do
conteúdo (a alternativa seria um `ResizeObserver` no filho interno, mais barato), e
`REDUCED_MOTION` não é considerado aqui (irrelevante, o CSS já corta a transição).

**Sugestão:** embrulhar `sync` em `requestAnimationFrame` com flag de pendência:
```js
let pending = false;
const sync = () => { if (pending) return; pending = true;
  requestAnimationFrame(() => { pending = false; /* leituras + escritas */ }); };
```

#### M8 — `updateAll()` é O(N²) em innerHTML
**Arquivo:** `static/app.js:873-895` → `730-795`

O laço chama `doUpdate(row.name, true)` sequencialmente; cada `doUpdate` faz **três** `render()`
completos (linhas 735, 750 e 789) mesmo no caminho `quiet`. Para 60 repositórios são ~180
reconstruções completas do `<tbody>` (cada uma com `countRows()` = 5 passes e `visibleRows()`),
sem virtualização. O efeito colateral perceptível é o `button-v2` "Atualizar pendentes"
perde/retoma o foco e a barra de rolagem da tabela pode "pular" durante a sequência.

**Sugestão:** em modo `quiet`, substituir `render()` por atualização cirúrgica da linha
(`tr[data-row-index="N"]`: só a coluna de estado e o `data-busy`); reservar o `render()` completo
para o fim do lote. Alternativamente, inserting as linhas uma vez e atualizando por patch.

#### M9 — Trabalho redundante por render
**Arquivo:** `static/app.js:169-197`, `356-388`

`countRows()` roda 5 `.filter()` completos sobre `state.rows` e `visibleRows()` mais um, todo
render, e o resultado é jogado fora por quem não precisa (ex.: `setBusy` chama `render()` só
para virar o esqueleto). Com busca a 150ms e 6 passes por evento, é desperdício mensurável.

**Sugestão:** derivar tudo em um único laço (uma vez por render, já que `rows` é o filtro
final), e cachear o resultado em `state.counts` para quem só precisa dos totais
(`setBusy` só precisa de `counts.behind`).

#### M10 — `localStorage` gravado a cada tecla da busca
**Arquivo:** `static/app.js:1107-1115`

`storeSet("alldown.query", …)` está **fora** do debounce (linha 1109, antes do `setTimeout` de
150ms). Cada tecla dispara uma escrita síncrona no storage de disco. É a causa mais provável de
"digitar parece travado" com muitos caracteres.

**Sugestão:** mover o `storeSet` para dentro do callback do debounce (`1111-1114`) ou usar
`requestIdleCallback` para persistir.

#### M11 — Sem compressão no servidor para 100KB de CSS
**Arquivo:** `static/app.py:102` (`StaticFiles` sem `GZipMiddleware`), assets em `static/`

`/static` é servido por `StaticFiles` puro: sem gzip nem brotli, sem `Cache-Control` explícito
(confia em `etag`/`last-modified`, o que gera 304 mas não reduz o cold load). O CSS somado é
99,3KB raw por 14,9KB gzip. Sem `.br`/`.gz` pré-comprimidos no repositório, o primeiro
carregamento transfere ~100KB de CSS + 47KB de JS desnecessariamente. Note também que
`tokens.css?v=1`, `components.css?v=1`, `shell.css?v=1` e `app.js?v=2` têm versões **hardcoded
e inconsistentes** entre si, e `theme.js` e as fontes não têm versão — um cachebuster manual
que sempre vai ficar inconsistente.

**Sugestão:** (a) adicionar `GZipMiddleware` (ou servir `.br`/`.gz` com `FileResponse` +
`Content-Encoding`); (b) substituir os `?v=` literais por um único build step/manifest ou
`mtime`-based versioning; (c) Considerar mover os primitives não usados (ver B6) para uma
folha separada, poupando ~7KB gzip.

#### M12 — CSP incompleta
**Arquivo:** `static/app.py:157-160` (fora do meu escopo de escrita — reportado)

```
default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'
```

Positivo e raro: **zero `unsafe-inline`**, sem `on*` no HTML, `theme.js` separado em arquivo
justamente por isso (comentário em `theme.js:1-3` está correto), e `X-Frame-Options: DENY`,
`X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer` presentes.
Faltam diretivas de blindagem: `object-src 'none'`, `base-uri 'none'`,
`frame-ancestors 'none'` (o X-Frame-Options cobre só navegadores legados) e
`form-action 'self'` (a página tem `<form action="#">` em `index.html:163`).
Também não há `Permissions-Policy` (ex.: `geolocation=()`, `camera=()`), irrelevante aqui mas
barato.

**Sugestão:** `default-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'`.

#### M13 — `XSS`: análise limpa, com duas observações deDefense-in-depth
**Arquivo:** `static/app.js:97-109` (`esc`), `356-388` (`render`), `492-503` (`toast`)

Auditei todos os caminhos de escrita no DOM:
- **`innerHTML` só em 3 lugares**: `app.js:384` (tabela), `496` (toast). Ambos compostos a partir
  de template literals onde **todo** dado externo passa por `esc()` —
  `row.name`, `row.error`, `row.remote_message`, `row.suggested_repo`, `row.tried[]`,
  `suggestion.full_name/url/stars`, `shortSha()`, `artifactLabel()`, `statusTag()`
  (`app.js:101-109, 141-167, 200-306`). **Nenhuma interpolação crua encontrada.**
- Dados vindos de `location.hash` (`app.js:401-410`) não chegam ao HTML: `view` e `filter` são
  validados contra allowlists (`VIEWS`, `FILTER_INFO`) e `query` só entra via
  `input.value` (propriedade, não markup).
- Dados de `localStorage` (`app.js:1066-1076`) são validados ou usados como `.value`
  (`alldown.filter` allowlist, `alldown.theme` === "light"|"dark", `alldown.auto` !== "0").
- `dom.log.textContent` e `say()` usam `textContent` — corretos.
- `icon(name)` (linha 97) interpola o nome, mas só recebe constantes de `TONE_ICON`
  (`app.js:84`); sem risco.
- `restoreRepoFocus()` (linha 352) monta um seletor com valores de `dataset` — o `action` é
  sempre um literal de `renderRow`; o `index` é numérico.

Observações: (1) `esc()` não escapa backtick nem `=`, o que é seguro **apenas** enquanto todos
os atributos permanecerem entre aspas duplas — nenhuma regra impede alguém de migrar para
atributos sem aspas; (2) `index.html:163` tem `<form action="#">` sem `method` — inócuo
(preventDefault em `app.js:1100`), mas um `nosubmit`/`<div>` eliminaria a superfície.

Nada a corrigir em termos de XSS hoy. O risco residual é de **defesa em profundidade**: a
correção depende de `esc()` ser lembrado em cada novo template — daí a recomendação de
template literals com escape obrigatório por construção ou revisão automatizada.

#### M14 — STYLEGUIDE.md desatualizado em relação ao código
**Arquivos:** `STYLEGUIDE.md:11-16, 55, 67, 71-73, 207` vs `static/tokens.css`, `static/theme.js`

O guia é bom e o código geralmente o segue, mas divergiu em pontos verificáveis:
- `STYLEGUIDE.md:55` — tabela diz `--v2-text-text-faint` = `#808080` nos dois temas; o código usa
  `#6b6b6b` (light) e `#999999` (dark) (`tokens.css:297, 394`). A mudança é **melhoria**
  deliberada e está documentada em comentário, mas a tabela precisa ser atualizada (mesma coisa
  deveria valer para `--v2-text-text-icon-muted`).
- `STYLEGUIDE.md:67` — `fg-warning` light = `#cb9f34`; o código usa `yellow-1100` `#68552b`
  (`tokens.css:331`) por causa de um 2,35:1 que o próprio código registra.
- `STYLEGUIDE.md:71-73` — "Um script **inline** antes da primeira pintura"; a implementação é
  `static/theme.js` externo, **por causa da CSP** (`theme.js:1-3`). O guia precisa registrar
  essa decisão, senão o próximo a mexer "simplifica" e o tema passa a ser bloqueado.
- `STYLEGUIDE.md:11-16` — a tabela de arquivos não lista `theme.js` nem `index.html`.
- `STYLEGUIDE.md:207` (regra 12, "zero estilo inline") vs `app.js:977-986`, que escreve
  `thumb.style.height`/`style.transform`. É funcional e justificável, mas é uma exceção que a
  regra deveria nomear explicitamente.
- `STYLEGUIDE.md:139` diz `data-table` "row 40" — confere (`components.css:1191`).
- Aderência **positiva** verificada: pesos 440/530/610 sem nenhum `font-weight: 400/500/600`
  literal; nenhum `transition: all`; nenhum `border: 1px` fora do bloco `forced-colors`
  (só `shell.css:498-499`); nenhum emoji; gradiente de 180° branco apenas em superfície
  (`components.css:320, 838`); `.5px` em vez de 1px em `tag`/`avatar`/`code`/`th`/`td`; ordem de
  carga correta (`index.html:16-18`); `tabular-nums` global (`components.css:29`) e alinhamento
  direito na coluna numérica (`components.css:1203`); `forced-colors` presente (`shell.css:493-502`);
  `prefers-reduced-motion` corta tudo (`components.css:1288-1296`) **e** é respeitado no JS
  (`app.js:79-82, 435, 507`).

**Sugestão:** um commit só de atualização do `STYLEGUIDE.md` (tabela de tokens + nota sobre
`theme.js` + exceção do scroll-thumb), já que o guia é a fonte de verdade do projeto.

---

### Baixa

| # | Arquivo:linha | Achado | Sugestão |
|---|---|---|---|
| B1 | `shell.css:361` | `font-size: 24px; line-height: 28px; letter-spacing: -0.4px` literais no `.stat-card__value` — viola a regra 12 ("só tokens nos valores") | Criar `--v2-text-stat-size/line/tracking` em `tokens.css` e usar |
| B2 | `shell.css:413` | `.log-viewport { max-height: min(60vh, 520px) }` — `vh` não desconta a barra de endereço no mobile | `min(60dvh, 520px)` |
| B3 | `tokens.css:360-371` | O bloco light re-declara `--v2-elevation-*` e `--v2-illustration-layer-*` com valores **idênticos** ao `:root` (`202-213`) | Remover as 12 linhas duplicadas do bloco light |
| B4 | `app.js:68-74` | `FILTER_INFO[*].label` nunca é lido (o texto vem do HTML) | Remover o campo ou usá-lo como fonte única do rótulo |
| B5 | `app.js:1100-1236` | Metade dos listeners é registrada no topo do módulo, fora de `init()` (que fica em `1065-1098`) — inicialização partida em dois lugares | Mover tudo para dentro de `init()`, ou documentar a divisão |
| B6 | `components.css:418-535, 540-596, 773-801, 988-1017, 1022-1066, 1071-1121` | ~350 linhas de primitives **não usados** (textarea, select, checkbox, tooltip, drawer, dialog, menu) no caminho crítico: 7,3KB gzip de CSS morto | Mover para `components-optional.css` carregado sob demanda, ou aceitar conscientemente (o STYLEGUIDE prevê a biblioteca completa) |
| B7 | `app.js:996-1062` | `handleAction` é uma cadeia de `if` de ~64 linhas com ~11 ramos; adicioná-la exige tocar no meio | Mapa `const ACTIONS = { "toggle-theme": applyTheme, … }` + validação de `data-action` no início |
| B8 | `app.js:1177-1192` | Dupla proteção no roteamento de clique: `event.stopPropagation()` no `repoList` **e** `!dom.repoList.contains(actionButton)` no listener global. Comportamento correto, mas a redundância mascara bugs futuros | Manter só o `contains()` no listener global, ou delegar tudo em um listener |
| B9 | `app.js:1184-1192` | O listener global de `click` roda em **todo** clique da página e faz dois `closest()` | Adicionar guarda por alvo (`if (!(event.target instanceof Element)) return;` + verificar `.closest("[data-view],[data-action]")` uma vez) |
| B10 | `app.js:1142, 1097` | `state.pathTimer` só é limpo no submit (`1102`); um scan disparado por outro caminho (switch de auto-detect, atalho `E`) pode deixar um timer pendente de 700ms causing um segundo scan | Extrair `cancelPendingScan()` e chamar em todos os gatilhos de `doScan` |
| B11 | `app.js:275-276, 1024-1052` | `state.confirmUpdate`/`confirmRollback` são indexados por `row.name`; dois repositórios com o mesmo nome no mesmo `path` nunca ocorreriam na prática, mas a chave é frágil | Indexar por índice de `state.rows` (ou por `name+sha`) |
| B12 | `app.js:962-965` | `focusScan()` espera 40ms (`setTimeout`) para focar o input — frágil e dependente de timing | Focar em `requestAnimationFrame` após o `setView`, ou tornar `setView` retornar o elemento a focar |
| B13 | `app.js:308-311, 376-382`; `components.css:1207` | Durante scan/update não há `aria-busy` na tabela: o esqueleto é puramente visual e `data-busy` só baixa opacidade e bloqueia o ponteiro | Adicionar `aria-busy="true"` no `<table>` (ou no `#repo-list`) em `setBusy(true)` |
| B14 | `index.html:244`; `app.js:240` | As linhas de formulário de mapeamento são `<tr>` extras com `colspan="7"`, o que quebra a contagem "linha N de M" do leitor de tela na tabela | Renderizar o formulário dentro da própria `<td>` da coluna de ações, ou marcar `role="presentation"` no `<tr>` auxiliar |
| B15 | `index.html:109-113` | O breadcrumb marca a página atual só com `<strong>`, sem `aria-current="page"`; `aria-current` é usado no nav lateral (`index.html:58`) | `aria-current="page"` no item atual do breadcrumb |
| B16 | `index.html:16-18, 19, 340`; `tokens.css:15-35` | Versionamento de assets inconsistente (`?v=1` nos três CSS, `?v=2` no `app.js`, nada no `theme.js` e nas fontes) e 3 fontes Inter (72KB) pré-carregadas sem condição | Ver M11; para as fontes, considerar `rel="preload"` só do peso 530 (o mais usado) e deixar 440/610 sob demanda |

---

### Informativo

- **I1 — Arquitetura do JS vanilla: pragmática, com 3 pontos de atrito.** Estado único e mutável
  (`state`, `app.js:50-66`), render por template literal + `innerHTML` (356-388), eventos
  majoritariamente delegados (`repoList` em 1177, `document` em 1184, `filters` em 1117/1122) e
  inicialização idempotente por guarda (`86-88`). O que funciona bem e vale registrar:
  * **Foco preservado na tabela** — `focusedRepoAction`/`restoreRepoFocus` (`343-354`) com
    `preventScroll: true` é a tratamento correto para re-render de lista focada (o único
    problema é a lacuna de A5);
  * **Rota por hash** (`parseHashState`/`writeHashState`/`applyHashState`, 401-468) com
    `replaceState` e allowlist — deep-link e botão "voltar" sem poluir o histórico;
  * **Erro de API tipado** (`ApiError` com `code` e getter `indeterminate`, 544-557) e
    `settleByRecheck` (588-600) — a distinção "recusa definitiva" vs "não sabemos" é
    corretamente transportada até a mensagem do usuário, e é a coisa mais bem pensada do arquivo;
  * **Preferências de `prefers-reduced-motion` no JS** (79-82, 435, 507) — raro e correto;
  * **Debounce** em busca (150ms) e caminho (700ms), **poll de log** de 8s condicionado a
    `visibilityState === "visible"` e à view ativa (`app.js:1087-1095`) — economy real;
  * `theme.js` bloqueante no `<head>` (`index.html:19`, sem `defer`) elimina o flash de tema.
- **I2 — `state.busy` é um único global** (`app.js:59`) que serializa toda a aplicação, com
  `BUSY_ACTIONS` (`996`) como allowlist. Funciona para app de uma tela, mas impede operações
  paralelas (ex.: dois `update-row` simultâneos, que seriam legítimos) e mistura "operação em
  curso" com "botão desabilitado". Um contador de operações em voo + desabilitado por elemento
  seria mais fiel.
- **I3 — Rosto de `prefers-reduced-motion` e `forced-colors` presentes, `prefers-contrast: more`
  ausente.** O bloco `forced-colors` (`shell.css:493-502`) cobre 5 primitives e as bordas de
  superfície, mas **não** os anéis de foco (o Windows HC descarta `outline` não-mapeado →
  foco invisível) nem `.status-dot`. Sugestão: dentro do bloco, `*:focus-visible { outline-color: Highlight; }`.
- **I4 — Segurança de frontend além de XSS:** não há segredos, tokens ou credenciais no cliente (o
  `GITHUB_TOKEN` nunca chega ao browser — `refreshToken`, `app.js:602-633`, recebe só
  `valid`/`remaining`/`limit`). As mutações não levam token anti-CSRF, e isso é aceitável porque
  o servidor valida `Origin`/`Sec-Fetch-Site` e restringe a `127.0.0.1` (`app.py:125-152`).
  `input autocomplete="off" spellcheck="false"` nos campos de caminho/URL está correto.
  `beforeunload` (`1203-1211`) é a única emissão de dados do cliente para o servidor fora das
  APIs e não vaza nada.
- **I5 — Sem error boundary.** Um `throw` em qualquer `render()` (por exemplo, um `row` com
  formato inesperado do servidor) derruba a aplicação inteira sem feedback — o único guard é o
  `throw` de DOM ausente (`app.js:86-88`), que também é fatal. Envolver `render()` e os handlers
  de ação em um `try/catch` que reporte via `say(..., "danger", true)` tornaria falhas de API
  visíveis em vez de silenciosas.

---

## 2. Verificação de contraste (medida, não estimada)

Método: WCAG 2.x (relativo-luminância, IEC 61966-2-1), calculado sobre os valores que
`tokens.css` resolve nos dois temas. Composição de `color-mix` foi resolvida antes do cálculo.
**Limiar**: 4,5:1 para texto normal; 3:1 para texto grande (≥24px ou ≥18,66px bold) e para
elementos gráficos/indicadores (WCAG 1.4.11).

### 2.1 Texto — aprovado

| Par | Light | Dark |
|---|---|---|
| `text-base` sobre `bg-base` | 17,34:1 | 14,87:1 (layer-01) |
| `text-base` sobre `bg-layer-01` | 17,34:1 | 14,87:1 |
| `text-muted` sobre `bg-base` / `layer-01` | 6,69 / 6,41 | 8,16 / 7,00 |
| `text-faint` sobre `bg-base` / `layer-01` / `layer-02` | 5,33 / 5,11 / 4,76 | 6,35 / 5,45 / 4,77 |
| `text-faint` sobre linha em hover | 4,89 | 5,45 |
| `text-faint` sobre `map-row` (color-mix 4%) | 4,85 | 5,29 |
| `tag` padrão: `muted` sobre `layer-02` | 5,97 | 6,12 |
| `code`: `muted` sobre `layer-02` | 5,97 | 6,12 |
| `text-accent` sobre `layer-01` | 4,97 | 8,26 |
| Botão `contrast`: `text-contrast` sobre `bg-contrast` | 15,52:1 | 6,41:1 |
| Botão `danger` / `warning`: fg sobre `bg-button-neutral` | 5,40 / 6,9 | 5,4 / 9,6 |
| `avatar-fg` sobre `avatar-bg-gray` | 6,69 | 6,69 |
| `state-danger` fg/bg | 5,29 | 5,42 |
| `state-warning` fg/bg | 6,88 | 6,78 |
| `state-info` fg/bg | 6,54 | 5,22 |
| `stat-card__value` (24px = texto grande, 3:1) | 4,18 / 5,81 / 6,88 / 7,08 | 8,49 / 5,68 / 10,32 / 5,53 |

### 2.2 Texto — reprovado

| Uso | Par | Razão | Req. | ID |
|---|---|---|---|---|
| `tag[data-variant=success]` (11px) e `.status-line[success]` (13px) | `#198b43` sobre `#e7f9ea` (light) | **3,97:1** | 4,5 | **A3** |
| — correction candidate | `#1d783c` (green-900) sobre `#e7f9ea` | 5,03:1 | 4,5 | ok |
| — correction candidate | `#196130` (green-1000) sobre `#e7f9ea` | 6,85:1 | 4,5 | ok |

Dark equivalente está aprovado (7,29:1), então a correção é **só** em `tokens.css:327`.

### 2.3 Não-texto / indicadores — reprovado

| Uso | Par | Razão | Req. | ID |
|---|---|---|---|---|
| Anel de foco sobre `bg-base` light | `#7698fd` sobre `#fff` | **2,73:1** | 3 | **A4** |
| Anel de foco sobre `bg-layer-01` light | `#7698fd` sobre `#fafafa` | **2,62:1** | 3 | **A4** |
| Anel de foco sobre `bg-layer-02` light | `#7698fd` sobre `#f2f2f2` | **2,54:1** | 3 | **A4** |
| Anel de foco sobre botão `contrast` dark | `#7698fd` sobre `#5c5c5c` | **2,45:1** | 3 | **A4** |
| Anel de foco dark (`#161616`/`#242424`) | `#7698fd` | 6,62 / 5,68 | 3 | ok |
| Ícones/leading icons `icon-muted` light | `#808080` sobre `#fafafa` | 3,78:1 | 3 | aprovado (margem 0,78) |
| Ícones `icon-muted` dark | `#808080` sobre `#242424` | 3,93:1 | 3 | aprovado |
| `.status-dot` (6px) — `fg-success`/`fg-warning`/`fg-danger` sobre base | light 5,3 / 6,9 / 5,4; dark 8,5 / 10,3 / 5,5 | | 3 | aprovado |

Observação de robustez: `--v2-icon-icon-muted` usa a **keyword CSS `gray`** (`tokens.css:305`,
`402`) em vez de `#808080` — resolve para `#808080` hoje, mas a keyword está em caminho de deprecação
 (`gray` é alias de `grey`); vale trocar por hex explícito para não depender de resolução de
palavra-chave, e subir para `#7a7a7a` (4,11:1 em `#fafafa`) se algum desses ícones virar texto.

Nota: **o light theme tem a folga mínima** em dois tokens (faint em layer-02 a 4,76 e
icon-muted em layer-01 a 3,78). Ambos passam, mas qualquer ajuste de superfície deve ser
reavaliado com esta tabela.

### 2.4 Não verificado por limitação de escopo

- Não houve renderização real (sem navegador); as razões são analíticas sobre os tokens
  resolvidos. Recomendo uma passada com axe/Pa11y em ambos os temas para fechar o que a
  análise estática não vê (ordem deFocus, contraste de gradiente com `backdrop-filter` em
  `components.css:1160-1161` do scroll-thumb, e o `color-mix` de `shell.css:393`).
- `forced-colors: active` e `prefers-contrast: more` não foram exercitados (ver I3).

---

## 3. Verificação de teclado (percurso real, sem mouse)

### 3.1 Ordem de tabulação e alcance

| # | Elemento | Resultado |
|---|---|---|
| 1 | `.skip-link` (`index.html:46`) | **OK.** Fica visível no `:focus-visible` (`components.css:101-105`) e, ao ser ativado, `app.js:1197-1202` foca `#conteudo` (`tabindex="-1"`). Passa de “2 tabs para dentro do conteúdo” para 1. |
| 2 | `.brand-lockup`, nav lateral, `.connection-card` | **OK.** Todos `<button>` com `:focus-visible` e `outline-offset: 2.5px` (`shell.css:74, 123, 151`). |
| 3 | `main` (`tabindex="-1"`) | Só por ação programática — correto. |
| 4 | `.page-shell__inner` (`tabindex="0"`, `index.html:138`) | **Falha parcial (M6).** Focalizável e rolável (bom, é o que permite rolar a página por teclado), mas `outline: none` sem reposição (`components.css:1134`) → sem indicador de foco. |
| 5 | `#in-path` + `#btn-scan` / `#btn-check` / `#btn-all` | **OK.** `Enter` no campo dispara `submit` → `doScan` (`index.html:163` + `app.js:1100-1104`); o anel do input vem do `:focus-within` do wrapper (`components.css:333`). |
| 6 | `#in-search` | **OK.** Filtra em tempo real (debounce 150ms). `aria-label` presente. |
| 7 | Filtros (5 botões) | **Falha (M1).** `role="radiogroup"`/`role="radio"` com 5 tab stops. `ArrowLeft`/`ArrowRight` funcionam (`app.js:1122-1131`); `Home`/`End` e roving tabindex, não. |
| 8 | Tabela | **Falha (M5).** `.table-scroll` (`index.html:230`) rola horizontalmente mas não é focalizável → 7 colunas inacessíveis por teclado quando a tabela é mais larga que o viewport. Alternativa: cada botão de ação dentro da linha já é alcançável por Tab, então o conteúdo é legível; o que falta é o **panorâmico**. |
| 9 | Botões de ação da linha | **OK, com ressalva.** `check-row` / `update-row` / `rollback-row` têm `aria-label` descritivo (`app.js:299-301`) e `title`. O foco **é** preservado após o re-render (`app.js:343-354`) — desde que a linha continue visível sob o filtro/busca corrente. Se a busca passar a excluir a linha, `restoreRepoFocus` não acha o alvo (`target` null, linha 353) e o foco cai no `<body>`. **Média:** sugerir guardar o próximo alvo (índice ±1) quando o atual some. |
| 10 | Formulário de mapeamento | **Falha (A5).** O input de URL é alcançável e rotulável (`aria-label` com o nome do repo, `app.js:244`), `Enter` **não** submete (não está em `<form>`; só o clique em “Salvar” funciona) e qualquer re-render apaga o valor. Sugestão: envolver o `.map-form` em `<form>` com `submit` → `save-map`. |
| 11 | Switches de Preferências | **Falha (A1).** Alvos de Tab e `role="switch"`/`aria-checked` corretos (`index.html:288`), `Space`/`Enter` disparam o clique nativo, mas **sem indicador de foco algum** (`components.css:654` — seletor no `<span>` não focalizável). |
| 12 | `<pre id="log">` (`tabindex="0"`) | **OK.** Permite rolar o log por teclado. |
| 13 | `.mobile-scrim` (`tabindex="-1"`) | Intencional (não é alvo de Tab). Consequência: fechar o menu por teclado depende de `Escape` (`app.js:1221`) ou de tabular de volta ao gatilho — que está atrás do scrim (M4). |
| 14 | Toast (botão de fechar) | Acessível por Tab, mas o toast **não é anunciado** ao aparecer (A2) e não recebe foco. |

### 3.2 Teclas globais

- `Escape` (`app.js:1214-1223`): cancela confirmação de atualização/reversão **e** fecha a sidebar.
  Comportamento correto e discoverível. Pequeno detalhe: após `say("Ação cancelada.")` o foco
  volta ao botão de linha via `restoreRepoFocus` — correto.
- `E` / `C` (`app.js:1228-1235`): **falha 2.1.4 (A6)** — sem modificador, sem forma de desativar.
- `E`/`C` não disparam dentro de `INPUT`/`TEXTAREA`/`SELECT` nem com modificador
  (`app.js:1224-1226`) — a guarda está certa, é a política que não está.
- Sem `event.altKey`+tecla nem `Tab` interceptado em lugar nenhum: **nenhum tab-nap trap
  global**, o que é o comportamento correto (e, por isso mesmo, destaca mais a ausência de trap
  *local* no drawer do menu — M4).

### 3.3 Foco em região rolável customizada

`initScrollThumb` (`app.js:968-993`) desenha um thumb de 12px com `pointer-events: none`
(`components.css:1145`) e esconde a scrollbar nativa (`scrollbar-width: none`,
`components.css:1133`). Consequência: a **única** forma de rolar a região principal é o
viewport focalizável — que não tem indicador de foco (M6). Combinando M6 com o fato de o
scrollbar ser visual-only, a navegação por teclado na região principal é funcional mas
**não perceptível**. Priorizar M6 junto com M5.

### 3.4 Veredito

O caminho crítico por teclado funciona (scan → check → filtro → atualização → reversão, tudo
alcançável por Tab, com dois-click→confirmação e `Escape` para cancelar), e a preservation
de foco no re-render da tabela é acima da média para app vanilla. As falhas de teclado são
concentradas em: **indicador de foco ausente** (switch, viewport de scroll), **alvos de Tab
excedentes** (radiogroup), **região rolável inalcançável** (tabela) e **atalhos de tecla
semopt-out**.

---

## 4. Ordem de correção sugerida

1. **A3** (uma linha, `tokens.css:327`) e **A1** (uma regra, `components.css:654`) — correções
   de uma linha cada que fecham uma falha de contraste AA e uma de foco AA.
2. **A2** (uma atributo em `index.html:338`) — devolve o feedback assíncrono a quem usa leitor
   de tela, justamente nos erros de operação.
3. **A4** (token por tema) + **M6** (uma regra de foco) — fecha 1.4.11 e 2.4.7 de uma vez.
4. **A5** — maior esforço, maior impacto de usuário; recomendado junto com **M8** (render cirúrgico
   por linha), que resolve A5, M8 e parte de M9 com uma mudança de estratégia de render.
5. **A6**, **M1**, **M3**, **M4** — teclado e teclado/mobile; cada um pequeno e isolado.
6. **M11** + **B6** — payload: gzip/brotli no servidor e poda de CSS morto.
7. **M14** + **M12** — documentação e headers; sem risco, evita regressão.
8. **M5**, **M7**, **M9**, **M10** — acabamentos de performance e navegação.
9. Resto de **B1–B16** e **I1–I5** como backlog de higiene.

**Verificações a repetir após as correções:** esta seção 2 (contraste) e a seção 3 (teclado),
`node --check static/app.js`, e um passe de axe/Pa11y em `dark` e `light` — que é a lacuna
declarada em 2.4.
