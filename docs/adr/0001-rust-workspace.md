# ADR 0001 — Workspace Rust e escolhas da v2

- **Status:** aceito (M0/M1 em andamento)
- **Data:** 2026-12-24

## Contexto

A reescrita do RepoDeck para Rust + GPUI Kit 1.1.0 precisa preservar o
comportamento da v1 Python (API, estado em disco, segurança) enquanto o produto
desktop nativo é construído. O plano completo está em
[`../REWRITE-RUST-GPUI.md`](../REWRITE-RUST-GPUI.md).

## Decisões

1. **Workspace com quatro crates de produção + desktop:**
   - `repodeck-domain`: modelos/DTOs, validação, erros; sem Tokio/rede/FS.
   - `repodeck-application`: portas (`GitHubClient`, `ArtifactUpdater`,
     `StateStore`, `Discovery`, `SettingsStore`), casos de uso, progresso e log.
   - `repodeck-adapters`: implementações concretas (settings/.env, state store,
     zipmeta, scanner, reqwest GitHub, updater com ZIP/journal/rollback).
   - `repodeck-server`: Axum 0.8 mantendo rotas/auth/headers da API v1; binário
     `repodeck-server`.
   - `repodeck-desktop`: app nativo com `gpui-kit = "=1.1.0"` (iniciado com o shell
     mínimo; views da M5/M6 entram nas próximas fases).
2. **Toolchain:** Rust stable ≥ 1.100 (exigência do GPUI Kit 1.1.0), edição
   2024, `#![forbid(unsafe_code)]` nos crates próprios.
3. **HTTP:** Axum 0.8 + tower-http 0.6 (gzip, headers, static legado durante a
   transição). O contrato de resposta continua em snake_case e erros
   `{"detail": ...}`, 429 com `Retry-After`.
4. **HTTP client:** reqwest 0.12 com rustls (sem OpenSSL do sistema), timeouts
   e caches TTL/limite equivalentes à v1. Downloads fazem validação de
   host/IP/DNS e redirects manuais antes de baixar.
5. **Persistência:** formatos da v1 preservados (`repos.json`,
   `.ghreposync/{state,config}.json`, backups, journals, migração
   `.alldown`); escrita atômica via tempfile + fsync + rename + permissão 0600,
   quarentena de JSON corrompido restaurando `.bak`.
6. **ZIP:** crate `zip` 2.x, extração manual validando path traversal,
   absolutos/drive letters e limites de entradas/tamanho; symlinks não são
   seguidos.
7. **Testes:** `cargo test --workspace` (unitários + integração de API com
   `tower::ServiceExt` e HTTP mockado com `wiremock`); Python v1 permanece
   como oráculo de paridade até o cutover.
8. **GPUI Kit:** versão pinada exata `=1.1.0`, engine oficial padrão;
   feature opcional `driver` para testes/automação. Views completas seguem o
   mapeamento de componentes do plano.

## Consequências

- A API Rust já roda headless sem Python; o frontend web v1 ainda é servido
  pelo Python até a M6/M8 (o servidor Rust também serve `static/` durante a
  transição).
- Enquanto a UI nativa não cobre a paridade, `master` permanece na v1.0.x e o
  trabalho acontece em `rewrite/rust-gpui`.
- Próximo passo: expandir testes de paridade v1×v2, completar views GPUI Kit e
  empacotamento (M5–M8).
