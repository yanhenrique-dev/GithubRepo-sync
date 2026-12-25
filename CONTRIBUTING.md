# Contribuindo com o RepoDeck

Obrigado por querer ajudar! O RepoDeck tem dois mundos no mesmo repositório:
- **v2 (oficial):** workspace Rust (`crates/repodeck-*`) + desktop nativo GPUI Kit e servidor Axum;
- **v1 (legado compatível):** FastAPI + JavaScript puro em `app.py`/`core/`/`static/`, congelado para rollback e dual-run.

## Antes de abrir um PR

```bash
source "$HOME/.cargo/env"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# v1 legado (continua intacta)
python -m venv .venv && source .venv/bin/activate
pip install -r requirements-dev.txt

.venv/bin/python -m pytest tests/ -q
node --test tests/js/*.test.mjs
for f in static/core.js static/api.js static/app.js static/theme.js; do node --check "$f"; done
.venv/bin/ruff check app.py core tray.py tests/
.venv/bin/pyright --pythonpath .venv/bin/python app.py core tray.py
```

O CI roda em Python 3.11–3.14, Node 22 e também verifica vazamento de segredos.

## Regras do projeto

- **Sem build no frontend.** `static/core.js`, `static/api.js`, `static/app.js` e
  `static/theme.js` são scripts clássicos; funções de topo são usadas pelos testes em `vm`.
- **Contrato antes da implementação.** Mudou a resposta HTTP? Atualize `core/contract.py`,
  regenere `static/contract/openapi.json` (comando em `docs/CONTRACT.md`) e ajuste o consumidor.
- **Sem segredos no repositório.** `.env`, tokens, `repos.json` de pastas reais e
  backups não entram no git.
- **Segurança de arquivos.** Toda alteração em `core/updater.py`/`core/state.py` deve
  preservar escrita atômica, confinamento de caminhos, limites de tamanho e a ordem dos locks.
- **Idioma.** Interface, documentação e mensagens de erro em português (pt-BR); código e
  nomes técnicos em inglês quando fizer sentido.

## Commits

Use mensagens curtas no padrão `tipo(escopo): resumo` (ex.: `fix(updater): ...`,
`docs: ...`, `feat(ui): ...`). Descreva no corpo o porquê e como o comportamento foi verificado.

## Reportando bugs

Abra uma issue usando o template de bug com passos para reproduzir, sistema e versão do
Python. Para falhas de segurança, siga [SECURITY.md](SECURITY.md) em vez de abrir issue pública.
