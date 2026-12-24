/* Journey coberta:
   J2 — "clico num card de resumo e o filtro da tabela muda; eu sei qual filtro
        está ativo sem precisar deduzir pelo conteúdo da lista".

   Contrato testado: paintSteps() sincroniza data-active E aria-pressed nos
   stat-cards de filtro (Todos/Em dia/Atualizar) conforme state.filter.
   O card "Revisão ou erro" não é filtro: é data-action="focus-review" e não
   carrega data-filter-link, então paintSteps não o toca. */
import test from "node:test";
import assert from "node:assert/strict";
import { loadApp } from "./load-app.mjs";

function fakeCard(filterLink, tone) {
  return {
    dataset: { filterLink, ...(tone ? { tone } : {}) },
    attrs: {},
    setAttribute(k, v) { this.attrs[k] = String(v); },
  };
}

test("stat-cards: aria-pressed acompanha o filtro ativo nos cards de filtro", () => {
  const { sandbox: s } = loadApp({});
  const cards = {
    all: fakeCard("all"),
    ready: fakeCard("ready", "success"),
    behind: fakeCard("behind", "warning"),
  };
  s.document.querySelectorAll = (sel) => (sel === "[data-filter-link]" ? Object.values(cards) : []);

  s.setFilter("behind");

  for (const [key, card] of Object.entries(cards)) {
    const expected = key === "behind" ? "true" : "false";
    assert.equal(card.dataset.active, expected, `data-active do card "${key}"`);
    assert.equal(card.attrs["aria-pressed"], expected, `aria-pressed do card "${key}"`);
  }

  s.setFilter("all");
  assert.equal(cards.all.attrs["aria-pressed"], "true", "aria-pressed volta para o card 'all'");
  assert.equal(cards.behind.attrs["aria-pressed"], "false", "card anterior desativa o aria-pressed");
});

test("stat-cards: card de revisão não é tratado como filtro", () => {
  const { sandbox: s } = loadApp({});
  // O card "Revisão ou erro" no HTML real não tem data-filter-link: ele é
  // data-action="focus-review". paintSteps itera [data-filter-link]; se a
  // query não devolve nada para ele, o card sobrevive intacto.
  const attention = {
    dataset: { tone: "info" },
    attrs: {},
    setAttribute(k, v) { this.attrs[k] = String(v); },
  };
  s.document.querySelectorAll = (sel) =>
    sel === "[data-filter-link]" ? [] : [attention];

  s.paintSteps();

  assert.equal(attention.dataset.active, undefined, "paintSteps não pode marcar o card de revisão como filtro");
  assert.deepEqual(attention.attrs, {}, "paintSteps não escreve atributos no card de revisão");
});
