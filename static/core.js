/* GithubRepo-sync — CAMADA A: núcleo puro (formatação + classificação + seleção).
   Script clássico: funções de topo continuam visíveis no realm compartilhado.
   Carregado antes de app.js; não toca no DOM. */

const STORE_PREFIX = "ghreposync.";
const LEGACY_STORE_PREFIX = "alldown.";
function legacyStoreKey(key) {
  return key.startsWith(STORE_PREFIX) ? LEGACY_STORE_PREFIX + key.slice(STORE_PREFIX.length) : null;
}
function storeGet(key) {
  try {
    const value = localStorage.getItem(key);
    if (value !== null) return value;
    const legacy = legacyStoreKey(key);
    if (!legacy) return null;
    const old = localStorage.getItem(legacy);
    if (old !== null) {
      try {
        localStorage.setItem(key, old);
        localStorage.removeItem(legacy);
      } catch { /* armazenamento somente leitura: usa o valor legado nesta sessão */ }
    }
    return old;
  } catch { return null; }
}
function storeSet(key, value) {
  try {
    localStorage.setItem(key, value);
    const legacy = legacyStoreKey(key);
    if (legacy) localStorage.removeItem(legacy);
  } catch { /* modo privado */ }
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

