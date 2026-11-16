/* Contadores e classificação — a divergência corrigida.
   Antes: linhas não mapeadas/com erro entravam em "atualizáveis"/"em dia" e
   `sum-attention` somava unmapped+error (contando duas vezes quem é os dois).
   Agora tudo deriva de classifyRow(), a fonte única. */
import test from "node:test";
import assert from "node:assert/strict";
import { loadApp, item } from "./load-app.mjs";

const { classifyRow, computeCounts, isAttentionRow, visibleRows, queueRows } = loadApp({}).sandbox;

const row = (over = {}) => ({
  name: "acme__widget",
  mapped: true,
  auto: false,
  behind: false,
  error: null,
  local_sha: "aaaaaaa",
  remote_sha: "bbbbbbb",
  owner: "acme",
  repo: "widget",
  github_url: "https://github.com/acme/widget",
  ...over,
});

test("classifyRow é a única fonte de status, atenção e contagem", () => {
  const cases = [
    [row({ error: "rate limit" }), "danger", true, false, false],
    [row({ mapped: false, behind: true }), "neutral", true, false, false],
    [row({ behind: true, local_sha: null }), "info", false, true, false],
    [row({ behind: true }), "warning", false, true, false],
    [row({ behind: false }), "success", false, false, true],
    [row({ behind: null }), "neutral", false, false, false],
  ];
  for (const [item, tone, attention, behind, ready] of cases) {
    const kind = classifyRow(item);
    assert.equal(kind.tone, tone);
    assert.equal(kind.isAttention, attention);
    assert.equal(kind.isBehind, behind);
    assert.equal(kind.isReady, ready);
    assert.equal(isAttentionRow(item), attention);
  }
});

test("contadores ignoram a fila: cards batem com a tabela", () => {
  const rows = [
    row({ name: "ok", behind: false }),
    row({ name: "pendente", behind: true }),
    row({ name: "sem-dono", mapped: false, behind: true }),
    row({ name: "quebrado", error: "rate limit" }),
  ];
  const counts = computeCounts(rows);
  assert.equal(counts.all, 4);
  assert.equal(counts.behind, 1);
  assert.equal(counts.ready, 1);
  assert.equal(counts.unmapped, 1);
  assert.equal(counts.error, 1);
  assert.equal(counts.attention, 2);
});

test("sum-attention conta a linha uma vez, mesmo sem dono E com erro", () => {
  const counts = computeCounts([row({ mapped: false, error: "rate limit" })]);
  assert.equal(counts.attention, 1);
  assert.equal(counts.unmapped, 1);
  assert.equal(counts.error, 1);
});

test("cards pintados após o scan conferem com a classificação", async () => {
  const items = [
    item({ name: "ok", behind: false }),
    item({ name: "pendente", behind: true }),
    item({ name: "sem-dono", mapped: false, behind: true, owner: null, repo: null, github_url: null }),
    item({ name: "quebrado", error: "rate limit" }),
  ];
  const { sandbox: s, dom, settle } = loadApp({
    scan: { path: "/base", items, zip_only: false, backup: true },
    check: [
      item({ name: "ok", behind: false }),
      item({ name: "pendente", behind: true }),
      item({ name: "quebrado", error: "rate limit" }),
    ],
  });
  await s.doScan({ path: "/base" });
  await settle();

  assert.equal(dom.get("sum-total").textContent, "4");
  assert.equal(dom.get("sum-ready").textContent, "1");
  assert.equal(dom.get("sum-behind").textContent, "1");
  assert.equal(dom.get("sum-attention").textContent, "2");
});

test("visibleRows/queueRows aceitam rows, filtro e busca explícitos", () => {
  const rows = [
    row({ name: "aa", behind: false }),
    row({ name: "bb", behind: true }),
    row({ name: "sem-dono", mapped: false }),
  ];
  assert.deepEqual(visibleRows(rows, "behind", "").map((r) => r.name), ["bb"]);
  assert.deepEqual(visibleRows(rows, "all", "aa").map((r) => r.name), ["aa"]);
  assert.deepEqual(queueRows(rows, "").map((r) => r.name), ["sem-dono"]);
});
