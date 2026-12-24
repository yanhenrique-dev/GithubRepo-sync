## O que mudou

<!-- Resumo curto e direto do problema e da solução. -->

## Como foi verificado

- [ ] `.venv/bin/python -m pytest tests/ -q`
- [ ] `node --test tests/js/*.test.mjs`
- [ ] `node --check` nos scripts de `static/`
- [ ] `.venv/bin/ruff check app.py core tray.py tests/`
- [ ] `.venv/bin/pyright --pythonpath .venv/bin/python app.py core tray.py`

## Checklist

- [ ] Contrato (`core/contract.py` + snapshot OpenAPI) atualizado se a API mudou
- [ ] Sem segredos, `.env`, backups ou estado local no diff
- [ ] Documentação atualizada quando necessário
