/* Migração do localStorage: chaves novas ghreposync.* lendo uma vez as
   antigas alldown.* sem perder preferências de quem já usava o app. */
import test from "node:test";
import assert from "node:assert/strict";
import { loadApp } from "./load-app.mjs";

test("storeGet migra chave legada alldown.* para ghreposync.*", () => {
  const { sandbox } = loadApp({});
  sandbox.localStorage.setItem("alldown.path", "/repos");
  assert.equal(sandbox.storeGet("ghreposync.path"), "/repos");
  assert.equal(sandbox.localStorage.getItem("ghreposync.path"), "/repos");
  assert.equal(sandbox.localStorage.getItem("alldown.path"), null);
});

test("storeGet devolve valor legado mesmo se a migração não puder ser gravada", () => {
  const { sandbox } = loadApp({});
  sandbox.localStorage.setItem("alldown.path", "/repos");
  sandbox.localStorage.setItem = () => { throw new Error("quota"); };
  assert.equal(sandbox.storeGet("ghreposync.path"), "/repos");
});

test("storeSet grava a chave nova e remove a legada", () => {
  const { sandbox } = loadApp({});
  sandbox.localStorage.setItem("alldown.theme", "light");
  sandbox.storeSet("ghreposync.theme", "dark");
  assert.equal(sandbox.storeGet("ghreposync.theme"), "dark");
  assert.equal(sandbox.localStorage.getItem("alldown.theme"), null);
});
