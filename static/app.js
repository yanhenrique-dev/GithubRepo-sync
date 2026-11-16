/* ==========================================================================
   RepoRefresh — aplicação
   Toda a UI é montada só com os primitives de components.css.
   Contrato de atributos: data-component / data-variant / data-size / data-state.
   ========================================================================== */
const $ = (id) => document.getElementById(id);

const dom = {
  root: document.documentElement,
  pageThumb: $("page-thumb"),
  main: $("conteudo"),
  repoList: $("repo-list"),
  reviewList: $("review-list"),
  reviewSection: $("review-section"),
  reviewCount: $("review-count"),
  libraryView: $("library-view"),
  activityView: $("activity-view"),
  settingsView: $("settings-view"),
  pathInput: $("in-path"),
  pathError: $("path-error"),
  pathCaption: $("path-caption"),
  lastCheck: $("last-check"),
  backupOff: $("backup-off"),
  search: $("in-search"),
  count: $("count"),
  status: $("status"),
  statusText: $("status-text"),
  liveStatus: $("live-status"),
  statusIcon: $("status").querySelector("use"),
  statusProgress: $("status-progress"),
  log: $("log"),
  tokenDot: $("token-dot"),
  tokenTitle: $("token-title"),
  tokenDetail: $("token-detail"),
  syncDot: $("sync-dot"),
  syncState: $("sync-state"),
  syncLabel: $("sync-label"),
  themeColor: $("theme-color"),
  themeIcon: document.querySelector('[data-action="toggle-theme"] use'),
  toastRegion: $("toast-region"),
  btnScan: $("btn-scan"),
  btnCheck: $("btn-check"),
  btnAll: $("btn-all"),
  btnAuto: $("btn-auto"),
  btnMode: $("btn-mode"),
  btnBackup: $("btn-backup"),
  btnShortcuts: $("btn-shortcuts"),
  labelShortcuts: $("label-shortcuts"),
  labelAuto: $("label-auto"),
  labelMode: $("label-mode"),
  labelBackup: $("label-backup"),
  filters: $("filters"),
};

const state = {
  base: "",
  rows: [],
  filter: "all",
  query: "",
  view: "library",
  auto: true,
  zipOnly: false,
  backup: true,
  busy: false,
  scanning: false,
  lastScanFailed: false,
  confirmRollback: null,
  confirmUpdate: null,
  mapOpen: new Set(),
  shortcuts: true,
  theme: "dark",
  pathTimer: null,
};

const FILTER_INFO = {
  // B4: sem `label` — o texto do filtro vive no HTML (index.html), fonte única.
  all: { test: () => true },
  behind: { test: (row) => row.behind === true },
  ready: { test: (row) => row.behind === false },
};

const VIEWS = ["library", "activity", "settings"];
const THEME_COLORS = { dark: "#161616", light: "#fafafa" };
const REDUCED_MOTION =
  typeof window.matchMedia === "function"
    ? window.matchMedia("(prefers-reduced-motion: reduce)")
    : { matches: false };

const TONE_ICON = { success: "check", warning: "alert", danger: "alert", info: "activity" };

/* Tempos de interação (ms). Nomeados para leitura: mudar debounce sem caçar literais. */
const SEARCH_DEBOUNCE_MS = 150;
const PATH_AUTO_SCAN_DELAY_MS = 700;
const TOAST_LIFETIME_MS = 4600;
const TOAST_HOVER_LIFETIME_MS = 2000;
const LOG_POLL_MS = 8000;
const MAX_TOASTS = 4;

if (!dom.repoList || !dom.reviewList || !dom.reviewSection || !dom.pathInput || !dom.status || !dom.pathError || !dom.themeColor || !dom.liveStatus) {
  throw new Error("RepoRefresh: interface não carregada");
}

/* ------------------------------------------------------------------ utils */
function storeGet(key) {
  try { return localStorage.getItem(key); } catch { return null; }
}
function storeSet(key, value) {
  try { localStorage.setItem(key, value); } catch { /* modo privado */ }
}
function icon(name, size) {
  const attr = size ? ` data-size="${size}"` : "";
  return `<svg class="icon"${attr} aria-hidden="true"><use href="#i-${name}"></use></svg>`;
}
function esc(value) {
  return String(value ?? "").replace(/[&<>"']/g, (char) => ({
    "&": "&amp;",
    "<": "&lt;",
    ">": "&gt;",
    '"': "&quot;",
    "'": "&#39;",
  }[char]));
}
function shortSha(value) {
  return value ? String(value).slice(0, 7) : "—";
}
function formatSize(bytes) {
  if (bytes == null) return "?";
  const value = Number(bytes);
  // NaN, Infinity e negativo são indício de dado ruim na API: mostra "?"
  // em vez de vazar "NaN B" / "-5,0 B" para a tela.
  if (!Number.isFinite(value) || value < 0) return "?";
  const units = ["B", "KB", "MB", "GB"];
  let amount = value;
  let index = 0;
  while (amount >= 1024 && index < units.length - 1) {
    amount /= 1024;
    index += 1;
  }
  // Bytes são contagens inteiras: "0 B", não "0,0 B".
  const rendered = index === 0 || amount >= 100
    ? String(Math.round(amount))
    : amount.toFixed(1).replace(".", ",");
  return `${rendered} ${units[index]}`;
}
function formatSpeed(bytesPerSecond) {
  const size = formatSize(bytesPerSecond);
  return size === "?" ? "?" : `${size}/s`;
}
function looksLikePath(value) {
  return value.length > 1 && (value.startsWith("/") || value.startsWith("~"));
}

/* Aceita "dono/repo" (com ou sem .git) e devolve URL canônica do GitHub.
   Qualquer outra coisa volta como veio — a validação de verdade é do servidor. */
function normalizeGitHubRef(value) {
  const v = String(value || "").trim();
  const short = /^([A-Za-z0-9_.-]+)\/([A-Za-z0-9_.-]+?)(?:\.git)?\/?$/.exec(v);
  if (short) return `https://github.com/${short[1]}/${short[2]}`;
  return v;
}

function isGitHubRepoUrl(value) {
  return /^https?:\/\/(www\.)?github\.com\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+/i.test(value);
}

/* Frescor do último check, derivado do last_check persistido pelo servidor
   (/api/scan devolve) ou marcado localmente ao fim de um /api/check. */
function latestCheckMs() {
  let max = 0;
  for (const row of state.rows) {
    const t = Date.parse(row.last_check || "");
    if (!Number.isNaN(t) && t > max) max = t;
  }
  return max;
}

function relativeChecked(ms) {
  const sec = Math.floor((Date.now() - ms) / 1000);
  if (sec < 45) return "checado agora mesmo";
  const min = Math.floor(sec / 60);
  if (min < 60) return `checado há ${min} min`;
  const hours = Math.floor(min / 60);
  if (hours < 24) return `checado há ${hours} h`;
  return `checado há ${Math.floor(hours / 24)} d`;
}

function renderLastCheck() {
  if (!dom.lastCheck) return;
  const max = latestCheckMs();
  if (!max) {
    dom.lastCheck.textContent = "nunca checado";
    dom.lastCheck.removeAttribute("title");
    return;
  }
  dom.lastCheck.textContent = relativeChecked(max);
  dom.lastCheck.title = `Última consulta ao GitHub: ${new Date(max).toLocaleString("pt-BR")}`;
}

/* ==========================================================================
   CAMADA A — núcleo puro: formatação, classificação e seleção.
   Sem document, sem fetch. Tudo parametrizado por (rows, filter, query) com
   defaults lendo state, para manter as assinaturas dos chamadores e dos testes.
   ========================================================================== */

/* Fonte única de classificação. statusInfo, countRows e isAttentionRow derivam
   daqui — antes a mesma regra vivia em 7 lugares e os cards podiam divergir da
   tabela (linhas não mapeadas eram contadas como "atualizáveis"). */
function classifyRow(row) {
  if (row.error) {
    return { tone: "danger", label: "Erro", detail: "Revisar atividade", isAttention: true, isBehind: false, isReady: false };
  }
  if (!row.mapped) {
    return { tone: "neutral", label: "Sem dono", detail: "Mapear repositório", isAttention: true, isBehind: false, isReady: false };
  }
  if (row.behind === true && !row.local_sha) {
    return { tone: "info", label: "Nunca sincronizado", detail: "Atualizar agora", isAttention: false, isBehind: true, isReady: false };
  }
  if (row.behind === true) {
    return { tone: "warning", label: "Atualizar", detail: "Commit remoto", isAttention: false, isBehind: true, isReady: false };
  }
  if (row.behind === false) {
    return { tone: "success", label: "Em dia", detail: "Commit verificado", isAttention: false, isBehind: false, isReady: true };
  }
  return { tone: "neutral", label: "Aguardando check", detail: "Comparar com GitHub", isAttention: false, isBehind: false, isReady: false };
}

function statusInfo(row) {
  const kind = classifyRow(row);
  return { tone: kind.tone, label: kind.label, detail: kind.detail };
}

function initials(row) {
  const source = row.owner && row.repo ? `${row.owner}${row.repo}` : row.name || "R";
  return source.replace(/[^a-z0-9]/gi, "").slice(0, 2).toUpperCase() || "R";
}

/* Tag de estado. O tone vem SEMPRE de statusInfo — os dois ramos de renderRow
   usam este helper, para que "Erro" nunca saia na cor de "info". */
function statusTag(status) {
  const variant = status.tone === "neutral" ? "" : ` data-variant="${status.tone}"`;
  return `<span data-component="tag"${variant} title="${esc(status.detail)}">${esc(status.label)}</span>`;
}

function artifactLabel(row) {
  const values = [];
  if (row.local_dir) values.push("pasta");
  if (row.zip_path) values.push("ZIP");
  return values.length ? values.join(" + ") : "sem artefato";
}

/* Cálculo puro e pintura separados: o mesmo totals serve para os cards e para
   o botão "Atualizar pendentes", sem escrever no DOM escondido dentro da conta. */
function computeCounts(rows = state.rows) {
  const counts = { all: rows.length, behind: 0, ready: 0, unmapped: 0, error: 0, attention: 0 };
  for (const row of rows) {
    const kind = classifyRow(row);
    if (kind.isAttention) counts.attention += 1;
    if (!row.mapped) counts.unmapped += 1;
    if (row.error) counts.error += 1;
    if (kind.isBehind) counts.behind += 1;
    if (kind.isReady) counts.ready += 1;
  }
  return counts;
}

function paintCounts(counts) {
  $("nav-count").textContent = String(counts.all);
  $("c-all").textContent = String(counts.all);
  $("c-behind").textContent = String(counts.behind);
  $("c-ok").textContent = String(counts.ready);
  $("sum-total").textContent = String(counts.all);
  $("sum-ready").textContent = String(counts.ready);
  $("sum-behind").textContent = String(counts.behind);
  $("sum-attention").textContent = String(counts.attention);
}

function countRows(rows = state.rows) {
  const counts = computeCounts(rows);
  paintCounts(counts);
  return counts;
}

/* Fila de revisão = sem vínculo OU com erro (os dois pedem ação). Busca vale
   para as duas zonas; o filtro segmented só filtra a tabela. */
function isAttentionRow(row) {
  return classifyRow(row).isAttention;
}

function matchQuery(row, query = state.query) {
  const term = String(query || "").trim().toLowerCase();
  if (!term) return true;
  const haystack = `${row.name || ""} ${row.owner || ""} ${row.repo || ""} ${row.github_url || ""}`.toLowerCase();
  return haystack.includes(term);
}

function visibleRows(rows = state.rows, filter = state.filter, query = state.query) {
  const test = FILTER_INFO[filter]?.test ?? FILTER_INFO.all.test;
  return rows.filter((row) => !isAttentionRow(row) && test(row) && matchQuery(row, query));
}

function queueRows(rows = state.rows, query = state.query) {
  return rows.filter((row) => isAttentionRow(row) && matchQuery(row, query));
}

/* ==========================================================================
   CAMADA B — view model: transforma estado em HTML. Nenhuma função aqui toca
   no DOM; os literais de markup são contrato dos testes e do CSS.
   ========================================================================== */
function renderIdentityCell(row, rowIndex) {
  const remoteName = row.owner && row.repo ? `${row.owner}/${row.repo}` : row.github_url || "GitHub";
  const note = row.error
    ? `<span class="repo-note" data-tone="danger">${icon("alert", "small")} ${esc(row.error)}</span>`
    : row.mapped
      ? row.remote_message
        ? `<span class="repo-note" title="${esc(row.remote_message)}">${icon("cloud", "small")} ${esc(row.remote_message)}</span>`
        : ""
      : row.suggested_repo
        ? `<span class="repo-note">${icon("spark", "small")} ${esc(row.suggested_repo)}</span>`
        : "";
  return `<div class="cell-stack">
      <div data-slot="data-table-identity">
        <span data-component="avatar-v2" data-size="normal" data-tone="gray">${esc(initials(row))}</span>
        <span data-slot="data-table-identity-copy">
          <span data-slot="data-table-identity-name">${esc(row.name)}</span>
          <span data-slot="data-table-identity-subtitle">${esc(remoteName)}</span>
        </span>
      </div>
      ${note}
    </div>`;
}

/* Formulário de vínculo, compartilhado pela fila de revisão. Sem o <tr>:
   o `<form>` vive dentro de .review-item__form. */
function mapFormInner(row, index) {
  const suggestions =
    row.suggestions && row.suggestions.length
      ? `<div class="map-suggestions">${row.suggestions
          .map(
            (suggestion, suggestionIndex) =>
              `<button class="map-suggestion" type="button" data-action="pick-suggestion" data-index="${index}" data-suggestion="${suggestionIndex}">
                <span class="map-suggestion__name">${esc(suggestion.full_name || suggestion.url || "GitHub")}</span>
                <span class="map-suggestion__stars">${esc(suggestion.stars ?? 0)} estrelas</span>
              </button>`
          )
          .join("")}</div>`
      : "";
  const tried =
    row.tried && row.tried.length
      ? `<span class="repo-note">${icon("search", "small")} ${esc(row.tried.join(" · "))}</span>`
      : "";
  return `<form class="map-form" data-map-form="${index}">
    <label class="text-input-v2" data-component="text-input-v2" for="url-${index}">
      <span data-slot="text-input-v2-value">
        <input id="url-${index}" data-url-input="${index}" type="text" inputmode="url" autocomplete="off" spellcheck="false" placeholder="dono/repo ou URL do GitHub…" aria-label="URL do GitHub para ${esc(row.name)}" data-slot="text-input-v2-input">
      </span>
    </label>
    <button class="button-v2" data-component="button-v2" data-variant="contrast" data-size="normal" type="submit" data-action="save-map" data-index="${index}" data-icon>
      ${icon("check")}<span>Salvar</span>
    </button>
    <button class="button-v2" data-component="button-v2" data-variant="neutral" data-size="normal" type="button" data-action="suggest" data-index="${index}" data-icon>
      ${icon("spark")}<span>Sugerir</span>
    </button>
  </form>
  ${tried ? `<div class="map-suggestions">${tried}</div>` : ""}
  ${suggestions}`;
}

function renderRow(row, index) {
  const status = statusInfo(row);
  const branch = row.branch || "main";

  const updating = state.confirmUpdate === row.name;
  const reverting = state.confirmRollback === row.name;
  const updateVariant = updating ? "warning" : row.behind === true ? "contrast" : "ghost";
  const updateTitle = updating
    ? "Clique de novo para confirmar a atualização"
    : row.behind === true
      ? "Atualizar para o commit remoto"
      : "Checar atualizações";

  const backupNote = state.backup ? " Com backup para reversão." : " Sem backup: sem reversão.";
  const hint = updating
    ? `<p class="rollback-hint">Atualizar baixa o commit remoto e substitui o conteúdo local.${backupNote} Clique de novo para confirmar.</p>`
    : reverting
      ? '<p class="rollback-hint">Reverter troca o estado atual pelo backup. Clique de novo para confirmar.</p>'
      : "";

  return `<tr tabindex="0" data-row-index="${index}"${row.busy ? ' data-busy="true"' : ""}>
      <td>${renderIdentityCell(row, index)}</td>
      <td>${row.auto ? `<span data-component="tag">${esc(branch)}</span>` : `<span data-component="tag" title="Branch fixada no mapeamento" data-high-contrast>${esc(branch)}</span>`}</td>
      <td><code>${esc(artifactLabel(row))}</code></td>
      <td><code>${esc(shortSha(row.local_sha))}</code></td>
      <td><code>${esc(shortSha(row.remote_sha))}</code></td>
      <td>${statusTag(status)}</td>
      <td data-align="end">
        <div class="repo-actions">
          <button data-component="icon-button-v2" data-variant="ghost" data-size="normal" type="button" data-action="check-row" data-index="${index}" title="Checar atualizações" aria-label="Checar ${esc(row.name)}">${icon("refresh")}</button>
          <button data-component="icon-button-v2" data-variant="${updateVariant}" data-size="normal" type="button" data-action="update-row" data-index="${index}" title="${esc(updateTitle)}" aria-label="${updating ? "Confirmar atualização" : "Atualizar"} de ${esc(row.name)}">${icon("cloud")}</button>
          <button data-component="icon-button-v2" data-variant="ghost" data-size="normal" type="button" data-action="rollback-row" data-index="${index}"${row.can_rollback === false ? " disabled" : ""} title="${row.can_rollback === false ? "Sem backup disponível" : reverting ? "Clique de novo para confirmar a reversão" : "Reverter para o backup"}" aria-label="Reverter ${esc(row.name)}">${icon("back")}</button>
        </div>
        ${hint}
      </td>
    </tr>`;
}

function renderLoading() {
  const cells = Array.from({ length: 7 }, () => "<td><span data-component=\"skeleton\" data-shape=\"text\"></span></td>").join("");
  return Array.from({ length: 4 }, () => `<tr>${cells}</tr>`).join("");
}

function renderEmpty() {
  let body;
  if (!state.base) {
    body = `<div data-component="empty-state" data-tone="info">
        <span data-slot="empty-state-icon">${icon("folder", "large")}</span>
        <p data-slot="empty-state-title">Escolha uma pasta para começar</p>
        <p data-slot="empty-state-body">Aponte para a pasta que guarda suas cópias. Nada sai desta máquina — só as consultas ao GitHub.</p>
        <div data-slot="empty-state-actions">
          <button class="button-v2" data-component="button-v2" data-variant="contrast" data-size="normal" type="button" data-action="focus-scan" data-icon>${icon("scan")}<span>Selecionar pasta</span></button>
        </div>
      </div>`;
  } else if (!state.rows.length) {
    body = `<div data-component="empty-state" data-tone="danger">
        <span data-slot="empty-state-icon">${icon("scan", "large")}</span>
        <p data-slot="empty-state-title">Nenhum repositório encontrado</p>
        <p data-slot="empty-state-body">O caminho pode estar vazio ou sem permissão de leitura. Nenhum arquivo foi alterado.</p>
        <div data-slot="empty-state-actions">
          <button class="button-v2" data-component="button-v2" data-variant="neutral" data-size="normal" type="button" data-action="focus-scan" data-icon>${icon("folder")}<span>Escolher outra pasta</span></button>
        </div>
      </div>`;
  } else {
    body = `<div data-component="empty-state" data-tone="info">
        <span data-slot="empty-state-icon">${icon("search", "large")}</span>
        <p data-slot="empty-state-title">Nenhum item neste filtro</p>
        <p data-slot="empty-state-body">Tente outro nome ou limpe os filtros para ver o inventário completo.</p>
        <div data-slot="empty-state-actions">
          <button class="button-v2" data-component="button-v2" data-variant="neutral" data-size="normal" type="button" data-action="reset-filter" data-icon>${icon("x")}<span>Limpar filtro</span></button>
        </div>
      </div>`;
  }
  return `<tr class="empty-row"><td colspan="7">${body}</td></tr>`;
}

/* Fila de revisão: um item por linha, assunto único = "isto pede ação sua".
   O formulário de vínculo só existe quando expandido (Mapear) — o accordion
   inline mantém o contexto e evita um <tr colspan=7> furando o grid da tabela. */
function renderReviewItem(row, index) {
  const isError = Boolean(row.error);
  const open = state.mapOpen.has(row.name);

  let hint;
  let hintIcon = "search";
  let hintTone = "";
  if (isError) {
    hint = row.error;
    hintIcon = "alert";
    hintTone = ' data-tone="danger"';
  } else if (Array.isArray(row.tried) && row.tried.length) {
    hint = `Tentativas: ${row.tried.join(" · ")}`;
  } else if (row.suggested_repo) {
    hint = `Sugestão automática: ${row.suggested_repo}`;
    hintIcon = "spark";
  } else {
    hint = "Não foi possível detectar o repositório remoto.";
  }

  const tag = isError
    ? '<span data-component="tag" data-variant="danger">Erro</span>'
    : '<span data-component="tag">Sem dono</span>';

  const actions = isError
    ? `<button class="button-v2" data-component="button-v2" data-variant="neutral" data-size="small" type="button" data-action="check-row" data-index="${index}" data-icon>${icon("refresh", "small")}<span>Checar de novo</span></button>`
    : `<button class="button-v2" data-component="button-v2" data-variant="${open ? "neutral" : "contrast"}" data-size="small" type="button" data-action="toggle-map" data-index="${index}" aria-expanded="${open ? "true" : "false"}" aria-controls="map-item-${index}" data-icon>${icon("chevron-down", "small")}<span>${open ? "Fechar" : "Mapear"}</span></button>`;

  const form = !isError && open
    ? `<div class="review-item__form" id="map-item-${index}">${mapFormInner(row, index)}</div>`
    : "";

  return `<div class="review-item" data-row-index="${index}"${row.busy ? ' data-busy="true"' : ""}>
    <span data-component="avatar-v2" data-size="normal" data-tone="gray">${esc(initials(row))}</span>
    <div class="review-item__body">
      <div class="review-item__line">
        <span class="review-item__name" title="${esc(row.name)}">${esc(row.name)}</span>
        <code class="review-item__artifact">${esc(artifactLabel(row))}</code>
        ${tag}
      </div>
      <span class="review-item__hint"${hintTone}>${icon(hintIcon, "small")}${esc(hint)}</span>
    </div>
    <div class="review-item__actions">${actions}</div>
    ${form}
  </div>`;
}

/* Tabela sem linhas auditáveis, fila com itens: aponta para cima em vez de
   mostrar um empty-state gigante redundante. */
function renderQueueNote() {
  return `<tr class="quiet-row"><td colspan="7">Todos os itens detectados estão na fila "Para revisar" acima.</td></tr>`;
}

/* As duas zonas (tabela e fila de revisão) podem conter o alvo de um foco ou
   um input de mapeamento: as buscas olham as duas. */
const zoneSources = () => [dom.repoList, dom.reviewList].filter(Boolean);

function focusedRepoAction() {
  const active = document.activeElement;
  if (!active) return null;
  if (!zoneSources().some((source) => source.contains(active))) return null;
  if (active.dataset.action == null || active.dataset.index == null) return null;
  return { action: active.dataset.action, index: active.dataset.index };
}

function restoreRepoFocus(focus) {
  if (!focus) return;
  const selector = `[data-action="${focus.action}"][data-index="${focus.index}"]`;
  for (const source of zoneSources()) {
    const target = source.querySelector(selector);
    if (target) {
      target.focus({ preventScroll: true });
      return;
    }
  }
}

/**
 * Rascunhos do formulário de mapeamento sobrevivem ao re-render.
 *
 * `render()` troca o innerHTML do <tbody> inteiro, o que destruía o <input> de URL
 * junto com o que o usuário tinha digitado — e o foco ia para o <body>, de modo que
 * o Tab recomeçava do topo. Qualquer evento dispava isso: digitar na busca (debounce
 * de 150 ms), trocar filtro, setBusy, update. O beforeunload que existe para avisar
 * "você tem texto não salvo" só cobre unload, não re-render — a proteção não cobria
 * o caso real. Chaveado por row.name, não por índice: o índice é a posição em
 * state.rows e muda quando a busca ou o filtro reordenam a tabela.
 */
function captureUrlDrafts() {
  const drafts = new Map();
  let focused = null;
  for (const source of zoneSources()) {
    source.querySelectorAll("[data-url-input]").forEach((input) => {
      const row = state.rows[Number(input.dataset.urlInput)];
      if (!row) return;
      if (input.value) drafts.set(row.name, input.value);
      if (input === document.activeElement) {
        focused = {
          index: Number(input.dataset.urlInput),
          start: input.selectionStart,
          end: input.selectionEnd,
        };
      }
    });
  }
  return { drafts, focused };
}

function restoreUrlDrafts(saved) {
  if (!saved) return;
  if (saved.drafts.size) {
    for (const source of zoneSources()) {
      source.querySelectorAll("[data-url-input]").forEach((input) => {
        const row = state.rows[Number(input.dataset.urlInput)];
        if (!row) return;
        const draft = saved.drafts.get(row.name);
        if (draft !== undefined) input.value = draft;
      });
    }
  }
  if (!saved.focused) return;
  let input = null;
  for (const source of zoneSources()) {
    input = source.querySelector(`[data-url-input="${saved.focused.index}"]`);
    if (input) break;
  }
  if (!input) return;
  input.focus({ preventScroll: true });
  // `type="url"` suporta seleção; se o valor não bater, o navegador ajusta sozinho.
  if (saved.focused.start !== null && input.setSelectionRange) {
    try {
      input.setSelectionRange(saved.focused.start, saved.focused.end);
    } catch {
      /* input sem seleção suportada: o foco já está restaurado */
    }
  }
}

/**
 * Atualiza só o <tr> de uma linha, sem reconstruir o <tbody> inteiro.
 *
 * No modo em lote (`updateAll`) cada `doUpdate` chamava `render()` três vezes, e
 * cada `render()` reescrevia as N linhas: 60 repositórios viravam ~180
 * reconstruções completas do <tbody>, com a barra de rolagem da tabela pulando e
 * o botão "Atualizar pendentes" perdendo e retomando o foco a cada passo.
 *
 * Só é usado no caminho `quiet`, em que todas as linhas do lote já estão
 * o formulário de vínculo vive na fila de revisão, não na tabela,
 * e esta troca só toca no <tbody>. Devolve false quando não dá para
 * fazer de forma cirúrgica, e o chamador cai no render() completo.
 */
function renderRowInPlace(row, index) {
  const current = dom.repoList.querySelector(`tr[data-row-index="${index}"]`);
  if (!current || typeof current.replaceWith !== "function") return false;
  const holder = document.createElement("tbody");
  holder.innerHTML = renderRow(row, index);
  const next = holder.firstElementChild;
  if (!next) return false;
  // a linha trocada leva junto os botões; se o foco estava nela, volta para ela
  const hadFocus =
    document.activeElement && current.contains && current.contains(document.activeElement);
  current.replaceWith(next);
  if (hadFocus) {
    const same = next.querySelector(`[data-action][data-index="${index}"]`);
    if (same) same.focus({ preventScroll: true });
  }
  return true;
}

/** render cirúrgico no caminho quiet, com queda para o render completo */
function renderProgress(row, index) {
  if (!renderRowInPlace(row, index)) render();
}

/* ==========================================================================
   CAMADA D — adaptador DOM: tudo que fala com document/window/localStorage.
   `render()` é o orquestrador público; `renderUnsafe()` só costura captura de
   foco/drafts → view model → aplicação no DOM.
   ========================================================================== */
function render() {
  // I5: error boundary — um row com formato inesperado do servidor derrubava
  // a app inteira sem feedback. Agora a falha vira mensagem, não tela morta.
  try {
    renderUnsafe();
  } catch (error) {
    say(`Falha ao desenhar a lista: ${error.message}`, "danger", true);
  }
}

function paintSteps() {
  // Nome mantido por compatibilidade com os testes; hoje só pinta os stat cards.
  // As etapas "Localizar/Comparar/Trocar" foram removidas da interface.
  document.querySelectorAll("[data-filter-link]").forEach((card) => {
    card.dataset.active = card.dataset.filterLink === state.filter ? "true" : "false";
    card.setAttribute("aria-pressed", card.dataset.active);
  });
}

function renderQueue(queued, order) {
  if (!queued.length) {
    dom.reviewSection.hidden = true;
    dom.reviewList.innerHTML = "";
    if (dom.reviewCount) dom.reviewCount.textContent = "0";
    return;
  }
  dom.reviewSection.hidden = false;
  if (dom.reviewCount) dom.reviewCount.textContent = String(queued.length);
  dom.reviewList.innerHTML = queued
    .map((row) => renderReviewItem(row, order.get(row) ?? -1))
    .join("");
}

/* Fronteira B→D: cálculo puro do que será pintado (extraído de renderUnsafe). */
function computeViewModel() {
  const rows = visibleRows();
  const queued = queueRows();
  const counts = computeCounts();
  const order = new Map();
  state.rows.forEach((row, rowIndex) => {
    if (!order.has(row)) order.set(row, rowIndex);
  });

  let html;
  if (state.busy && !state.rows.length && state.scanning) {
    html = renderLoading();
  } else if (rows.length) {
    html = rows.map((row) => renderRow(row, order.get(row) ?? -1)).join("");
  } else if (queued.length) {
    html = renderQueueNote();
  } else {
    html = renderEmpty();
  }
  return { rows, queued, counts, order, html };
}

function applyViewModel(view) {
  paintCounts(view.counts);
  dom.count.textContent = `${view.rows.length} de ${state.rows.length}`;
  dom.pathCaption.textContent = state.base || "Nenhuma pasta";
  renderLastCheck();
  if (dom.search.value !== state.query) dom.search.value = state.query;

  dom.filters.querySelectorAll("[data-filter]").forEach((button) => {
    const active = button.dataset.filter === state.filter;
    button.toggleAttribute("data-pressed", active);
    button.setAttribute("aria-checked", active ? "true" : "false");
  });
  syncFilterTabIndex();
  paintSteps();

  renderQueue(view.queued, view.order);
  dom.repoList.innerHTML = view.html;

  dom.btnAll.disabled = state.busy || !state.base || view.counts.behind === 0;
  const allLabel = $("btn-all-label");
  if (allLabel) {
    allLabel.textContent = view.counts.behind > 0 ? `Atualizar pendentes (${view.counts.behind})` : "Atualizar pendentes";
  }
}

function renderUnsafe() {
  const focus = focusedRepoAction();
  const drafts = captureUrlDrafts();
  applyViewModel(computeViewModel());
  restoreRepoFocus(focus);
  restoreUrlDrafts(drafts);
}

/* ------------------------------------------------------------------ theme */
function applyTheme(theme, persist = true) {
  state.theme = theme === "light" ? "light" : "dark";
  dom.root.dataset.colorScheme = state.theme;
  dom.themeColor.setAttribute("content", THEME_COLORS[state.theme]);
  dom.themeIcon.setAttribute("href", state.theme === "dark" ? "#i-moon" : "#i-sun");
  if (persist) storeSet("alldown.theme", state.theme);
}

/* ------------------------------------------------------------- hash router */
/* ==========================================================================
   CAMADA E — roteadorHash + controlador de ações. Tabela ACTIONS + um único
   dispatcher de clique; adicionar ação exige atualizar ACTIONS/BUSY_ACTIONS.
   ========================================================================== */
function parseHashState() {
  const raw = String(location.hash || "").replace(/^#\/?/, "");
  if (!raw) return {};
  const [viewPart, queryPart] = raw.split("?");
  const params = new URLSearchParams(queryPart || "");
  const view = VIEWS.includes(viewPart) ? viewPart : null;
  const filterParam = params.get("filter");
  const filter = filterParam && FILTER_INFO[filterParam] ? filterParam : null;
  return { view, filter, query: params.get("q") };
}

function writeHashState() {
  const params = new URLSearchParams();
  if (state.filter !== "all") params.set("filter", state.filter);
  if (state.query) params.set("q", state.query);
  const query = params.toString();
  const next = `#/${state.view}${query ? `?${query}` : ""}`;
  if (location.hash !== next) history.replaceState(null, "", next);
}

function setView(view, options = {}) {
  if (!VIEWS.includes(view)) return;
  state.view = view;
  dom.libraryView.hidden = view !== "library";
  dom.activityView.hidden = view !== "activity";
  dom.settingsView.hidden = view !== "settings";
  document.querySelectorAll("[data-view]").forEach((item) => {
    if (!item.classList.contains("nav-item")) return;
    const active = item.dataset.view === view;
    if (active) item.setAttribute("aria-current", "page");
    else item.removeAttribute("aria-current");
  });
  dom.main.scrollTo({ top: 0, behavior: REDUCED_MOTION.matches ? "auto" : "smooth" });
  if (options.write !== false) writeHashState();
}

function setFilter(filter, options = {}) {
  if (!FILTER_INFO[filter]) return;
  state.filter = filter;
  storeSet("alldown.filter", state.filter);
  render();
  if (options.write !== false) writeHashState();
}

function applyHashState() {
  const parsed = parseHashState();
  let changed = false;
  if (parsed.view && parsed.view !== state.view) {
    state.view = parsed.view;
    changed = true;
  }
  if (parsed.filter && parsed.filter !== state.filter) {
    state.filter = parsed.filter;
    storeSet("alldown.filter", state.filter);
    changed = true;
  }
  if (parsed.query != null && parsed.query !== state.query) {
    state.query = parsed.query;
    storeSet("alldown.query", state.query);
    changed = true;
  }
  if (changed) {
    setView(state.view, { write: false });
    render();
  }
}

/* ------------------------------------------------------------------ status */
function setPathError(message) {
  dom.pathError.textContent = message;
  dom.pathError.hidden = false;
  dom.pathInput.setAttribute("aria-invalid", "true");
  dom.pathInput.closest("[data-component=text-input-v2]").setAttribute("data-invalid", "");
}

function clearPathError() {
  dom.pathError.textContent = "";
  dom.pathError.hidden = true;
  dom.pathInput.removeAttribute("aria-invalid");
  dom.pathInput.closest("[data-component=text-input-v2]").removeAttribute("data-invalid");
}

function announce(message) {
  // Espelha em #live-status (região viva permanente, fora das <section hidden>).
  // Limpar e reescrever no frame seguinte é o que faz o leitor de tela reanunciar
  // quando a mesma mensagem se repete — sem isso, "Ação cancelada." duas vezes
  // seguidas só falaria uma.
  dom.liveStatus.textContent = "";
  const text = String(message);
  if (REDUCED_MOTION.matches) {
    dom.liveStatus.textContent = text;
  } else {
    requestAnimationFrame(() => {
      dom.liveStatus.textContent = text;
    });
  }
}

function say(message, tone = "info", showToast = false) {
  dom.status.dataset.tone = tone;
  dom.statusText.textContent = message;
  dom.statusIcon.setAttribute("href", `#i-${TONE_ICON[tone] || "check"}`);
  announce(message);
  if (showToast) toast(message, tone);
}

function toast(message, tone = "info") {
  const item = document.createElement("div");
  item.setAttribute("data-component", "toast-v2");
  item.setAttribute("data-tone", tone);
  item.innerHTML = `
    <div data-slot="toast-v2-header">
      <span data-slot="toast-v2-icon">${icon(TONE_ICON[tone] || "check")}</span>
      <div data-slot="toast-v2-content">
        <p data-slot="toast-v2-title">${esc(message.length > 90 ? `${message.slice(0, 88)}…` : message)}</p>
      </div>
    </div>
    <button data-component="icon-button-v2" data-variant="ghost-muted" data-size="small" type="button" data-slot="toast-v2-close" aria-label="Fechar notificação">${icon("x", "small")}</button>`;

  const dismiss = () => {
    item.setAttribute("data-state", "closed");
    window.setTimeout(() => item.remove(), REDUCED_MOTION.matches ? 0 : 140);
  };

  item.querySelector("[data-slot=toast-v2-close]").addEventListener("click", dismiss);
  dom.toastRegion.appendChild(item);
  while (dom.toastRegion.children.length > MAX_TOASTS) dom.toastRegion.firstElementChild.remove();
  // Não some sob o mouse: hover pausa, saída rearma com 2s.
  let dismissTimer = window.setTimeout(dismiss, TOAST_LIFETIME_MS);
  item.addEventListener("mouseenter", () => window.clearTimeout(dismissTimer));
  item.addEventListener("mouseleave", () => {
    window.clearTimeout(dismissTimer);
    dismissTimer = window.setTimeout(dismiss, TOAST_HOVER_LIFETIME_MS);
  });
}

function setBusy(value) {
  state.busy = value;
  dom.btnScan.disabled = value;
  dom.btnCheck.disabled = value || !state.base;
  setVariant(dom.btnAll, value || !state.base || state.rows.every((row) => row.behind !== true) ? "neutral" : "contrast");
  dom.syncDot.dataset.tone = value ? "busy" : "ok";
  dom.syncState.dataset.tone = value ? "busy" : "ok";
  dom.syncLabel.textContent = value ? "processando" : "pronto";
  dom.statusProgress.hidden = !value;
  // aria-busy: esqueleto é só visual, sem isso leitor de tela não sabe que a tabela
  // está carregando (WCAG 4.1.3). data-busy só baixa opacidade e bloqueia ponteiro.
  const table = document.getElementById("repo-table");
  if (table) table.setAttribute("aria-busy", value ? "true" : "false");
  // O render precisa acompanhar a virada de busy: sem isso nao aparece o
  // esqueleto durante a espera da rede (/api/scan tem timeout de 900 s) e,
  // pior, um scan que volte vazio deixa a tabela presa no skeleton.
  render();
}

/* Troca data-variant preservando os outros atributos do botão. */
function setVariant(element, variant) {
  if (element.dataset.variant !== variant) element.dataset.variant = variant;
}

/* -------------------------------------------------------------------- api */

/* Erro tipado. `code` faz parte do contrato entre a camada de rede e quem
   chama: é o que permite distinguir "recusa definitiva" de "não deu para
   saber", que em um app que apaga diretório não é a mesma coisa.
     TIMEOUT — o cliente desistiu, mas o servidor pode ter concluído
     NETWORK — servidor fora do ar; estado no disco é desconhecido
     HTTP    — o servidor respondeu e recusou; nada foi feito
*/
/* ==========================================================================
   CAMADA C — transporte HTTP e casos de uso. ApiError é `class` (escopo lexical)
   de propósito: os testes leem error.name/code/status, não o símbolo global.
   ========================================================================== */
class ApiError extends Error {
  constructor(message, code, status = 0) {
    super(message);
    this.name = "ApiError";
    this.code = code;
    this.status = status;
  }

  /* Indeterminado = não sabemos o que aconteceu no disco. Numa operação
     destrutiva, tratar isso como falha mente para o usuário. */
  get indeterminate() {
    return this.code === "TIMEOUT" || this.code === "NETWORK";
  }
}

async function api(path, options = {}, timeoutMs = 90000) {
  const controller = timeoutMs > 0 ? new AbortController() : null;
  const timer = controller ? window.setTimeout(() => controller.abort(), timeoutMs) : null;
  try {
    const request = { ...options };
    if (!request.signal && controller) request.signal = controller.signal;
    const response = await fetch(path, request);
    const payload = await response.json().catch(() => ({}));
    if (!response.ok) {
      const detail = payload && payload.detail;
      throw new ApiError(
        typeof detail === "string" ? detail : `HTTP ${response.status}`,
        "HTTP",
        response.status
      );
    }
    return payload;
  } catch (error) {
    if (error instanceof ApiError) throw error;
    if (error && error.name === "AbortError") throw new ApiError("Tempo esgotado", "TIMEOUT");
    throw new ApiError(`Servidor local não respondeu: ${error.message}`, "NETWORK");
  } finally {
    if (timer) window.clearTimeout(timer);
  }
}

/* Reconsulta o GitHub para descobrir o que de fato aconteceu depois de um
   erro indeterminado. Devolve "desconhecido" quando nem a reconsulta
   responde — aí, e só aí, cabe dizer que não se sabe. */
async function settleByRecheck(name) {
  try {
    const result = await api(`/api/check?path=${encodeURIComponent(state.base)}`, {}, 60000);
    const found = (result.items || []).find((entry) => entry.name === name);
    if (!found) return { known: false };
    if (found.error) return { known: true, done: false, reason: found.error };
    if (found.behind === false) return { known: true, done: true };
    if (found.behind === true) return { known: true, done: false, reason: "o commit remoto ainda não é o local" };
    return { known: false };
  } catch {
    return { known: false };
  }
}

async function refreshToken() {
  const dot = dom.tokenDot;
  const fail = (title, detail) => {
    dot.dataset.tone = "error";
    dom.tokenTitle.textContent = title;
    dom.tokenDetail.textContent = detail;
  };
  try {
    const result = await api("/api/token", {}, 8000);
    if (result.rate_limited) {
      dot.dataset.tone = "warn";
      dom.tokenTitle.textContent = "Limite da API";
      dom.tokenDetail.textContent = "aguardando reset";
    } else if (result.valid === false) {
      fail("Token inválido", "verificar GITHUB_TOKEN");
    } else if (result.configured && result.valid) {
      dot.dataset.tone = "ok";
      dom.tokenTitle.textContent = "GitHub conectado";
      dom.tokenDetail.textContent = `${result.remaining ?? "?"}/${result.limit ?? "?"} requests`;
    } else if (result.configured && result.valid === null) {
      dot.dataset.tone = "warn";
      dom.tokenTitle.textContent = "Status desconhecido";
      dom.tokenDetail.textContent = "aguardando GitHub";
    } else {
      dot.dataset.tone = "warn";
      dom.tokenTitle.textContent = "Modo sem token";
      dom.tokenDetail.textContent = result.limit ? `${result.remaining}/${result.limit} requests` : "60 requests/hora";
    }
  } catch {
    fail("API offline", "servidor local indisponível");
  } finally {
    const tag = document.getElementById("token-status-tag");
    if (tag) {
      const tone = dot.dataset.tone;
      tag.textContent = tone === "ok" ? "Conectado" : tone === "error" ? "Inválido" : "Sem token";
      tag.setAttribute("data-variant", tone === "ok" ? "success" : tone === "error" ? "danger" : "warning");
    }
  }
}

async function saveTokenFrom() {
  const input = document.getElementById("in-token");
  const token = input ? String(input.value || "").trim() : "";
  if (!token) {
    say("Cole um token do GitHub antes de salvar.", "warning", true);
    if (input) input.focus();
    return;
  }
  try {
    await api("/api/token", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ token }),
    });
    if (input) input.value = "";
    await refreshToken();
    say("Conexão com o GitHub configurada. O token ficou só nesta máquina.", "success", true);
  } catch (error) {
    say(`Não foi possível salvar o token: ${error.message}`, "danger", true);
  }
}

async function removeToken() {
  try {
    await api("/api/token", { method: "DELETE" });
    await refreshToken();
    say("Token removido. O app voltou ao modo sem token (60 consultas/hora).", "info", true);
  } catch (error) {
    say(`Não foi possível remover o token: ${error.message}`, "danger", true);
  }
}

async function refreshLog() {
  try {
    const result = await api("/api/log", {}, 10000);
    dom.log.textContent = `${(result.lines || []).join("\n")}\n`;
    dom.log.parentElement.scrollTop = dom.log.parentElement.scrollHeight;
  } catch {
    /* o log é best-effort */
  }
}

async function doScan(options = {}) {
  const path = options.path || dom.pathInput.value.trim();
  if (!path) {
    setPathError("Informe a pasta de repositórios.");
    say("Informe a pasta de repositórios.", "warning", true);
    dom.pathInput.focus();
    return;
  }
  if (state.busy && options.allowBusy !== true) return;
  cancelPendingScan();
  state.scanning = true;
  state.confirmRollback = null;
  state.confirmUpdate = null;
  storeSet("alldown.path", path);
  setBusy(true);
  say("Escaneando pasta…", "info");
  try {
    const result = await api(`/api/scan?path=${encodeURIComponent(path)}`, {}, 900000);
    state.base = result.path || path;
    state.rows = result.items || [];
    state.zipOnly = Boolean(result.zip_only);
    state.backup = result.backup !== false;
    state.lastScanFailed = false;
    clearPathError();
    paintSwitches();
    render();
    const mapped = state.rows.filter((row) => row.mapped).length;
    if (!state.rows.length) say("Pasta vazia: nenhum repositório encontrado.", "warning");
    else if (!mapped) say(`${state.rows.length} cópias encontradas. Nenhuma tem vínculo com o GitHub ainda.`, "warning");
    else say(`${mapped} de ${state.rows.length} cópias identificadas. Vamos comparar com o upstream.`, "success", true);
    if (state.auto && mapped) await doCheck(true);
  } catch (error) {
    state.lastScanFailed = true;
    // Não sobrescreve o que o usuário digitou após esta tentativa falhar.
    if (dom.pathInput.value.trim() === path) {
      dom.pathInput.value = state.base || "";
      storeSet("alldown.path", state.base || "");
      dom.pathInput.focus();
    }
    setPathError(`Falha no scan: ${error.message}`);
    say(`Falha no scan: ${error.message}`, "danger", true);
  } finally {
    state.scanning = false;
    setBusy(false);
    refreshLog();
  }
}

async function doCheck(fromScan = false) {
  if (!state.base) {
    say("Selecione uma pasta primeiro.", "warning", true);
    return;
  }
  if (state.busy && !fromScan) return;
  state.confirmRollback = null;
  state.confirmUpdate = null;
  if (!fromScan) setBusy(true);
  say("Consultando commits no GitHub…", "info");
  try {
    const result = await api(`/api/check?path=${encodeURIComponent(state.base)}`, {}, 900000);
    const checkedItems = result.items || [];
    const previousByName = Object.fromEntries(state.rows.map((row) => [row.name, row]));
    const unmappedRows = state.rows.filter((row) => !row.mapped);
    state.rows = [
      ...unmappedRows,
      ...checkedItems.map((item) => {
        const merged = { ...(previousByName[item.name] || {}), ...item };
        merged.error = item.error || null;
        if (item.error) merged.behind = null;
        // O servidor persiste checked_at com o mesmo instante; isto mantém o
        // frescor visível mesmo antes de um novo scan.
        merged.last_check = new Date().toISOString();
        return merged;
      }),
    ];
    render();
    const errors = checkedItems.filter((item) => item.error).length;
    const updates = checkedItems.filter((item) => item.behind === true).length;
    if (errors) say(`${errors} ${errors === 1 ? "cópia não pôde ser verificada" : "cópias não puderam ser verificadas"}. Nenhum arquivo foi alterado.`, "warning", true);
    else if (updates) say(`${updates} ${updates === 1 ? "cópia divergiu" : "cópias divergiram"} do upstream. Nada foi alterado ainda.`, "warning", true);
    else say("Suas cópias estão fiéis ao upstream.", "success", true);
  } catch (error) {
    say(`Falha no check: ${error.message}`, "danger", true);
  } finally {
    if (!fromScan) setBusy(false);
    refreshLog();
  }
}

async function doUpdate(name, quiet = false) {
  if (state.busy && !quiet) return false;
  const row = state.rows.find((item) => item.name === name);
  if (!row || !row.mapped || (!quiet && row.behind !== true)) return false;
  const index = state.rows.indexOf(row);
  const paint = () => (quiet ? renderProgress(row, index) : render());
  if (!quiet) setBusy(true);
  row.busy = true;
  paint();
  say(`Atualizando ${name}…`, "info");
  try {
    const result = await api("/api/update", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ path: state.base, name }),
    }, 900000);
    row.local_sha = result.remote_sha;
    row.behind = false;
    row.error = null;
    row.can_rollback = Boolean(result.backup);
    if (result.zip_only) row.zip_path = result.path;
    else row.local_dir = result.path;
    const packageSize = `${formatSize(result.old_bytes)} → ${formatSize(result.new_bytes)}`;
    const backupNote = result.backup ? ` Backup salvo em .bak — você pode reverter.` : ` Sem backup: esta troca não pode ser revertida.`;
    say(`${name} agora está fiel ao upstream. ${packageSize}.${backupNote}`, "success", true);
    return true;
  } catch (error) {
    // Tempo esgotado não é sinônimo de fracasso: o servidor pode ter
    // concluído a troca depois de o cliente desistir. Reconsulta antes de
    // dizer que falhou.
    if (error instanceof ApiError && error.indeterminate) {
      const verdict = await settleByRecheck(name);
      if (verdict.known && verdict.done) {
        row.local_sha = row.remote_sha;
        row.behind = false;
        row.error = null;
        paint();
        say(`${name} foi atualizado, mas a resposta se perdeu. O estado em disco confere.`, "success", true);
        return true;
      }
      if (verdict.known) {
        row.error = verdict.reason;
        paint();
        say(`Falha em ${name}: ${verdict.reason}`, "danger", true);
        return false;
      }
      row.error = error.message;
      paint();
      say(
        `${name}: deu tempo esgotado e não deu para confirmar o estado. Reexecute o check antes de tentar de novo.`,
        "warning",
        true
      );
      return false;
    }
    row.error = error.message;
    say(`Falha em ${name}: ${error.message}`, "danger", true);
    return false;
  } finally {
    // O `finally` é quem faz o último paint: nos caminhos de sucesso e de erro
    // removemos o render() do try/catch, que era seguido imediatamente por este
    // aqui sem nada visível no meio — metade das reconstruções do <tbody>.
    row.busy = false;
    paint();
    if (!quiet) {
      setBusy(false);
      refreshLog();
    }
  }
}

async function doRollback(name) {
  if (state.busy) return;
  const row = state.rows.find((item) => item.name === name);
  if (!row) return;
  setBusy(true);
  row.busy = true;
  render();
  say(`Revertendo ${name}…`, "info");
  try {
    const result = await api("/api/rollback", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ path: state.base, name }),
    }, 900000);
    row.local_sha = null;
    row.behind = null;
    row.error = null;
    row.can_rollback = false;
    render();
    say(`${name} voltou ao backup${result.zip_only ? " no modo ZIP" : ""}. Seu estado anterior foi restaurado.`, "success", true);
  } catch (error) {
    say(`Falha ao reverter: ${error.message}`, "danger", true);
  } finally {
    row.busy = false;
    render();
    setBusy(false);
    refreshLog();
  }
}

async function mapRepo(index, url) {
  if (state.busy) return;
  const row = state.rows[index];
  const clean = normalizeGitHubRef(url);
  if (!row || !clean) {
    say("Informe uma URL do GitHub ou dono/repo.", "warning", true);
    return;
  }
  if (!isGitHubRepoUrl(clean)) {
    say("Use dono/repo (ex.: acme/widget) ou uma URL do GitHub.", "warning", true);
    return;
  }
  setBusy(true);
  try {
    await api("/api/map", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ path: state.base, name: row.name, url: clean }),
    }, 90000);
    row.suggestions = null;
    row.error = null;
    say(`${row.name} mapeado. Atualizando biblioteca…`, "success", true);
    await doScan({ allowBusy: true, path: state.base });
  } catch (error) {
    say(`Falha ao mapear: ${error.message}`, "danger", true);
  } finally {
    setBusy(false);
  }
}

async function suggestRepo(index) {
  if (state.busy) return;
  const row = state.rows[index];
  if (!row) return;
  const query = row.suggested_repo || row.name;
  say(`Buscando donos para ${query}…`, "info");
  try {
    const result = await api(`/api/suggest?q=${encodeURIComponent(query)}`, {}, 30000);
    row.suggestions = result.items || [];
    render();
    say(
      row.suggestions.length ? `${row.suggestions.length} sugestões encontradas.` : "Nenhuma sugestão encontrada. Cole a URL manualmente.",
      row.suggestions.length ? "success" : "warning",
      true
    );
  } catch (error) {
    say(`Falha ao buscar sugestões: ${error.message}`, "danger", true);
  }
}

async function updateAll() {
  const rows = visibleRows().filter((row) => row.mapped && row.behind === true);
  if (!rows.length) {
    say("Nenhuma atualização disponível nesta lista.", "info", true);
    return;
  }
  state.confirmRollback = null;
  setBusy(true);
  let succeeded = 0;
  let failed = 0;
  for (const row of rows) {
    const ok = await doUpdate(row.name, true);
    if (ok) succeeded += 1;
    else failed += 1;
  }
  setBusy(false);
  say(
    failed ? `${succeeded} atualizados, ${failed} com falha.` : `${succeeded} repositórios atualizados.`,
    failed ? "warning" : "success",
    true
  );
  refreshLog();
}

/* --------------------------------------------------------------- switches */
function paintSwitches() {
  const paint = (button, label, on, onText, offText) => {
    button.toggleAttribute("data-checked", on);
    button.setAttribute("aria-checked", on ? "true" : "false");
    label.textContent = on ? onText : offText;
  };
  paint(dom.btnAuto, dom.labelAuto, state.auto, "Ativa", "Pausada");
  paint(dom.btnMode, dom.labelMode, state.zipOnly, "Só ZIP", "Pastas");
  paint(dom.btnBackup, dom.labelBackup, state.backup, "Ativo", "Desligado");
  paint(dom.btnShortcuts, dom.labelShortcuts, state.shortcuts, "Ligados", "Desligados");
  // Badge persistente na Biblioteca quando o backup está desligado: sem ele,
  // o risco só aparece no hint do segundo clique, com a decisão já tomada.
  if (dom.backupOff) dom.backupOff.hidden = state.backup;
}

async function postFlag(endpoint, payload, apply) {
  if (state.busy) return;
  if (!state.base) {
    say("Selecione uma pasta primeiro.", "warning", true);
    return;
  }
  setBusy(true);
  try {
    const result = await api(endpoint, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ path: state.base, ...payload }),
    }, 90000);
    apply(result);
    paintSwitches();
    render();
    await doScan({ allowBusy: true, path: state.base });
  } catch (error) {
    say(`Não foi possível alterar a preferência: ${error.message}`, "danger", true);
  } finally {
    setBusy(false);
    refreshLog();
  }
}


function focusScan() {
  // B12: sem setTimeout(40) frágil — o foco acontece no próximo frame,
  // depois que setView tirou o hidden da Biblioteca.
  setView("library");
  cancelPendingScan();
  const focus = () => dom.pathInput.focus({ preventScroll: false });
  if (typeof window.requestAnimationFrame === "function") window.requestAnimationFrame(focus);
  else focus();
}

/* Toolbar da biblioteca: sticky no topo do viewport de rolagem, com sombra só
   quando efetivamente "colada". Sentinel zero-height dispara o corte — um
   scroll listener faria o mesmo com mais código; IntersectionObserver já é o
   padrão do repo (ResizeObserver em initScrollThumb). */
function initToolbarSticky() {
  const toolbar = document.querySelector(".library-toolbar");
  const root = dom.main.querySelector("[data-slot=scroll-view-viewport]");
  if (!toolbar || !root || typeof IntersectionObserver !== "function") return;
  const sentinel = document.createElement("div");
  sentinel.setAttribute("aria-hidden", "true");
  sentinel.style.height = "0";
  toolbar.parentNode.insertBefore(sentinel, toolbar);
  const observer = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        toolbar.classList.toggle("is-stuck", !entry.isIntersecting);
      }
    },
    { root, threshold: 0 },
  );
  observer.observe(sentinel);
}

/* ------------------------------------------------------------ scroll thumb */
function initScrollThumb() {
  const viewport = dom.main.querySelector("[data-slot=scroll-view-viewport]");
  const thumb = dom.pageThumb;
  if (!viewport || !thumb) return;

  let pending = false;
  let lastState = { top: -1, height: -1, visible: "" };
  const sync = () => {
    if (pending) return;
    pending = true;
    requestAnimationFrame(() => {
      pending = false;
      const { scrollTop, scrollHeight, clientHeight } = viewport;
      const scrollable = scrollHeight - clientHeight;
      if (scrollable <= 2) {
        if (lastState.visible !== "false") {
          thumb.dataset.visible = "false";
          thumb.style.height = "0px";
          lastState = { top: -1, height: -1, visible: "false" };
        }
        return;
      }
      const ratio = clientHeight / scrollHeight;
      const height = Math.max(24, Math.round(clientHeight * ratio));
      const offset = Math.round((scrollTop / scrollable) * (clientHeight - height));
      if (lastState.height === height && lastState.top === offset && lastState.visible === "true") return;
      lastState = { top: offset, height, visible: "true" };
      thumb.dataset.visible = "true";
      thumb.style.height = `${height}px`;
      thumb.style.transform = `translateY(${offset}px)`;
    });
  };

  viewport.addEventListener("scroll", sync, { passive: true });
  new ResizeObserver(sync).observe(viewport);
  new MutationObserver(sync).observe(viewport, { childList: true, subtree: true });
  sync();
}

/* ------------------------------------------------------------------ ações */
const BUSY_ACTIONS = new Set(["check-row", "update-row", "rollback-row", "save-map", "suggest", "pick-suggestion", "refresh", "refresh-log"]);

// B10: o timer de auto-scan (700ms) ficava pendente quando outro gatilho
// disparava o scan (submit, atalho E, switch auto) — dois scans em sequência.
function cancelPendingScan() {
  if (state.pathTimer) {
    window.clearTimeout(state.pathTimer);
    state.pathTimer = null;
  }
}

function resetFilterAndQuery() {
  state.filter = "all";
  state.query = "";
  storeSet("alldown.filter", "all");
  storeSet("alldown.query", "");
  render();
  writeHashState();
}

function refreshOrFocus() {
  if (state.base) doCheck();
  else focusScan();
}

/* Abre/fecha o formulário de vínculo de um item da fila. Set permite mais de
   um aberto; os rascunhos sobrevivem porque a captura cobre a fila também. */
function toggleMapItem(index) {
  const row = state.rows[index];
  if (!row) return;
  if (state.mapOpen.has(row.name)) state.mapOpen.delete(row.name);
  else state.mapOpen.add(row.name);
  render();
}

/* Card "Revisão ou erro": leva para a fila em vez de filtrar a tabela. */
function focusReview() {
  if (dom.reviewSection.hidden) {
    say("Nada para revisar: todos os itens estão mapeados e sem erros.", "success", true);
    return;
  }
  dom.reviewSection.scrollIntoView({ behavior: REDUCED_MOTION.matches ? "auto" : "smooth", block: "start" });
  const first = dom.reviewList.querySelector("button");
  if (first) first.focus({ preventScroll: true });
}

function confirmUpdateRow(index) {
  const row = state.rows[index];
  if (row?.behind === true) {
    if (state.confirmUpdate !== row.name) {
      state.confirmUpdate = row.name;
      state.confirmRollback = null;
      render();
      say(`Confirme a atualização de ${row.name}: clique no botão de novo.`, "warning", true);
      return;
    }
    state.confirmUpdate = null;
    doUpdate(row.name);
  } else {
    doCheck();
  }
}

function confirmRollbackRow(index) {
  const name = state.rows[index]?.name;
  if (!name) return;
  if (state.confirmRollback !== name) {
    state.confirmRollback = name;
    state.confirmUpdate = null;
    render();
    say(`Confirme a reversão de ${name}: clique no botão de novo.`, "warning", true);
    return;
  }
  state.confirmRollback = null;
  doRollback(name);
}

function saveMapFrom(index) {
  const input = zoneSources()
    .map((source) => source.querySelector(`[data-url-input="${index}"]`))
    .find(Boolean);
  mapRepo(index, input?.value);
}

function pickSuggestion(index, element) {
  const suggestion = state.rows[index]?.suggestions?.[Number(element.dataset.suggestion)];
  if (suggestion) mapRepo(index, suggestion.url);
}

// B7: tabela em vez de cadeia de ifs — adicionar ação = adicionar entrada,
// sem tocar no meio do despachante. Ações desconhecidas são ignoradas.
const ACTIONS = {
  "toggle-theme": () => applyTheme(state.theme === "dark" ? "light" : "dark"),
  "focus-scan": () => focusScan(),
  "refresh-token": () => refreshToken(),
  "save-token": () => saveTokenFrom(),
  "remove-token": () => removeToken(),
  "refresh-log": () => refreshLog(),
  "reset-filter": () => resetFilterAndQuery(),
  "refresh": () => refreshOrFocus(),
  "check-row": () => refreshOrFocus(),
  "update-row": (index) => confirmUpdateRow(index),
  "rollback-row": (index) => confirmRollbackRow(index),
  "toggle-map": (index) => toggleMapItem(index),
  "focus-review": () => focusReview(),
  "save-map": (index) => saveMapFrom(index),
  "suggest": (index) => suggestRepo(index),
  "pick-suggestion": (index, element) => pickSuggestion(index, element),
};

function handleAction(action, element) {
  const handler = ACTIONS[action];
  if (!handler) return;
  const index = Number(element.dataset.index);
  if (state.busy && BUSY_ACTIONS.has(action)) return;
  if (action !== "update-row" && state.confirmUpdate) {
    state.confirmUpdate = null;
    render();
  }
  try {
    handler(index, element);
  } catch (error) {
    say(`Falha na ação: ${error.message}`, "danger", true);
  }
}

/* -------------------------------------------------------------------- init */
function init() {
  state.query = storeGet("alldown.query") || "";
  const storedFilter = storeGet("alldown.filter");
  if (FILTER_INFO[storedFilter]) state.filter = storedFilter;
  const initialHash = parseHashState();
  if (initialHash.view) state.view = initialHash.view;
  if (initialHash.filter) state.filter = initialHash.filter;
  if (initialHash.query != null) state.query = initialHash.query;

  applyTheme(storeGet("alldown.theme") || dom.root.dataset.colorScheme || "dark", false);
  state.auto = storeGet("alldown.auto") !== "0";
  state.shortcuts = storeGet("alldown.shortcuts") !== "0";
  dom.pathInput.value = storeGet("alldown.path") || "";

  paintSwitches();
  render();
  setBusy(false);
  setView(state.view);
  registerEvents();
  initScrollThumb();
  initToolbarSticky();
  refreshToken();
  refreshLog();

  let logTimer = null;
  function scheduleLogRefresh() {
    if (logTimer) clearTimeout(logTimer);
    logTimer = setTimeout(() => {
      const active = document.visibilityState === "visible" && state.view === "activity";
      (active ? refreshLog() : Promise.resolve()).finally(scheduleLogRefresh);
    }, LOG_POLL_MS);
  }
  scheduleLogRefresh();
  // O frescor do check envelhece com o relógio, não com os eventos: reaplica a cada 30 s.
  window.setInterval(renderLastCheck, 30000);

  if (state.auto && looksLikePath(dom.pathInput.value.trim())) window.setTimeout(doScan, 120);
}


/* Roving tabindex: o APG exige UM tab stop no radiogroup, não cinco. Só o filtro
   marcado é tabbável; as setas movem foco e seleção, como manda o padrão. */
function syncFilterTabIndex() {
  dom.filters.querySelectorAll("[data-filter]").forEach((button) => {
    const checked = button.getAttribute("aria-checked") === "true";
    button.setAttribute("tabindex", checked ? "0" : "-1");
  });
}

function validatePathInput() {
  // Valida no `input`, não no `blur`: no blur o foco já saiu do campo, então o
  // erro aparecia exatamente no caso que o leitor de tela não consegue anunciar
  // (WCAG 3.3.1 / 4.1.3). Aqui o foco ainda está no input.
  const value = dom.pathInput.value.trim();
  if (!value || looksLikePath(value)) {
    clearPathError();
    return true;
  }
  setPathError("O caminho deve começar com / ou ~");
  return false;
}

/* B5: todos os listeners nascem em registerEvents(), não espalhados no topo
   do módulo. Antes metade era registrada fora de init() — inicialização
   partida em dois lugares. */
let searchTimer = null;

function registerEvents() {
  $("form-path").addEventListener("submit", (event) => {
    event.preventDefault();
    doScan();
  });

  dom.search.addEventListener("input", (event) => {
    state.query = event.target.value;
    window.clearTimeout(searchTimer);
    searchTimer = window.setTimeout(() => {
      storeSet("alldown.query", state.query);
      render();
      writeHashState();
    }, SEARCH_DEBOUNCE_MS);
  });

  dom.filters.addEventListener("click", (event) => {
    const button = event.target.closest("[data-filter]");
    if (button) setFilter(button.dataset.filter);
  });

  dom.filters.addEventListener("keydown", (event) => {
    const keys = ["ArrowLeft", "ArrowRight", "Home", "End"];
    if (!keys.includes(event.key)) return;
    const buttons = Array.from(dom.filters.querySelectorAll("[data-filter]"));
    const current = buttons.indexOf(document.activeElement);
    if (current === -1) return;
    event.preventDefault();
    let next;
    if (event.key === "Home") next = 0;
    else if (event.key === "End") next = buttons.length - 1;
    else next = (current + (event.key === "ArrowRight" ? 1 : -1) + buttons.length) % buttons.length;
    buttons[next].focus();
    setFilter(buttons[next].dataset.filter);
  });

  dom.btnCheck.addEventListener("click", () => doCheck());
  dom.btnAll.addEventListener("click", updateAll);

  dom.btnAuto.addEventListener("click", () => {
    state.auto = !state.auto;
    storeSet("alldown.auto", state.auto ? "1" : "0");
    paintSwitches();
    say(state.auto ? "Detecção automática ativada." : "Detecção automática pausada.", "info", true);
    const value = dom.pathInput.value.trim();
    if (state.auto && looksLikePath(value) && value !== state.base) doScan();
  });

  dom.btnMode.addEventListener("click", () => {
    const next = !state.zipOnly;
    postFlag("/api/mode", { zip_only: next }, (result) => {
      state.zipOnly = Boolean(result.zip_only);
      say(state.zipOnly ? "Modo somente ZIP ativado." : "Modo pasta ativado.", "success", true);
    });
  });

  dom.btnBackup.addEventListener("click", () => {
    const next = !state.backup;
    postFlag("/api/backup", { backup: next }, (result) => {
      state.backup = Boolean(result.backup);
      say(state.backup ? "Backup ativado." : "Backup desligado.", "success", true);
    });
  });

  // Preferência só do cliente: não vai ao servidor (WCAG 2.1.4 exige forma de
  // desativar atalho de tecla única).
  dom.btnShortcuts.addEventListener("click", () => {
    state.shortcuts = !state.shortcuts;
    storeSet("alldown.shortcuts", state.shortcuts ? "1" : "0");
    paintSwitches();
    say(
      state.shortcuts
        ? "Atalhos de teclado ligados: E escaneia, C checa."
        : "Atalhos de teclado desligados.",
      "info",
      true
    );
  });

  dom.pathInput.addEventListener("input", () => {
    const valid = validatePathInput();
    const value = dom.pathInput.value.trim();
    if (!valid) {
      say("Caminho inválido: deve começar com / ou ~", "warning", true);
      return;
    }
    if (!state.auto || !looksLikePath(value)) return;
    if (value === state.base && !state.lastScanFailed) return;
    window.clearTimeout(state.pathTimer);
    state.pathTimer = window.setTimeout(doScan, PATH_AUTO_SCAN_DELAY_MS);
  });

  dom.pathInput.addEventListener("blur", () => {
    // Só cobre autofill do navegador, que não dispara `input`. Não anuncia de novo:
    // se o erro já está visível, `role="alert"` já o comunicou.
    const value = dom.pathInput.value.trim();
    if (!value || looksLikePath(value) || !dom.pathError.hidden) return;
    setPathError("O caminho deve começar com / ou ~");
  });

  // B8/B9: um único despachante de clique. Antes havia stopPropagation no
  // repoList + contains() no global — redundância que mascarava bugs — e o
  // listener global fazia 2× closest() em todo clique da página. Agora: guarda
  // barata por alvo, um closest() para view/action/filter-link.
  document.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const target = event.target.closest("[data-view],[data-action],[data-filter-link]");
    if (!target) return;
    if (target.dataset.view) {
      setView(target.dataset.view);
      return;
    }
    if (target.dataset.filterLink) {
      setFilter(target.dataset.filterLink);
      return;
    }
    if (target.dataset.action) handleAction(target.dataset.action, target);
  });

  // Enter no formulário de mapeamento salva (antes só o clique em Salvar).
  // O submit é delegado: as linhas são recriadas a cada render.
  dom.repoList.addEventListener("submit", (event) => {
    const form = event.target.closest?.("[data-map-form]");
    if (!form || !dom.repoList.contains(form)) return;
    event.preventDefault();
    saveMapFrom(Number(form.dataset.mapForm));
  });

  const tokenForm = document.getElementById("form-token");
  tokenForm?.addEventListener("submit", (event) => {
    event.preventDefault();
    saveTokenFrom();
  });

  window.addEventListener("hashchange", applyHashState);

  document.querySelector(".skip-link")?.addEventListener("click", (event) => {
    event.preventDefault();
    const viewport = dom.main.querySelector("[data-slot=scroll-view-viewport]");
    viewport?.scrollTo({ top: 0 });
    dom.main.focus({ preventScroll: true });
  });
  window.addEventListener("beforeunload", (event) => {
    const dirty = Array.from(document.querySelectorAll("[data-url-input]")).some(
      (input) => String(input.value || "").trim() !== ""
    );
    if (dirty) {
      event.preventDefault();
      event.returnValue = "";
    }
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      if (state.mapOpen.size) {
        state.mapOpen.clear();
        render();
        say("Mapeamentos fechados.", "info");
        return;
      }
      if (state.confirmRollback || state.confirmUpdate) {
        state.confirmRollback = null;
        state.confirmUpdate = null;
        render();
        say("Ação cancelada.", "info");
      }
      return;
    }
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    if (event.shiftKey) return;
    if (!state.shortcuts) return;
    if (event.repeat) return; // segurar a tecla nao deve repetir a operacao
    const tag = event.target?.tagName || "";
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (event.target?.isContentEditable) return;
    const key = event.key.toLowerCase();
    if (key === "e") {
      event.preventDefault();
      doScan();
    }
    if (key === "c") {
      event.preventDefault();
      doCheck();
    }
  });
}

init();
