# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/);
versões seguem [SemVer](https://semver.org/lang/pt-BR/).

## [1.0.0] — 2026-12-23

### Mudado
- Projeto renomeado para **GithubRepo-sync** (antes AllDown / RepoRefresh), com lançador
  `githubreposync.sh`, variáveis `GHREPOSYNC_*`, estado em `.ghreposync/`, chaves de
  interface `ghreposync.*` e User-Agent próprio.
- Migração automática de instalações antigas: `.alldown/` → `.ghreposync/`, chaves
  `localStorage` `alldown.*` → `ghreposync.*`, fallback para `ALLDOWN_*` /
  `REPOREFRESH_PORT`, alias `reporefresh.sh` e substituição do atalho da bandeja.
- Documentação reorganizada em `docs/` (ARCHITECTURE, CONTRACT, STYLEGUIDE e arquivo histórico),
  README reescrito, adicionados CONTRIBUTING, SECURITY, templates de issue/PR e Dependabot.
- Dependências separadas em `requirements.txt` (runtime), `requirements-tray.txt` (bandeja)
  e `requirements-dev.txt` (testes/lint), mantendo o CI livre de bibliotecas gráficas.

### Corrigido
- **Segurança do modo remoto:** `GHREPOSYNC_ALLOW_REMOTE=1` agora exige segredo
  compartilhado e autentica todas as chamadas `/api/*` (Bearer, header ou cookie HttpOnly).
- **Recuperação de trocas interrompidas:** journal com fsync antes/depois do swap e
  reconciliação no próximo scan/update/rollback; retenção inteligente de backups.
- **Estado corrompido:** JSON inválido vai para quarentena preservada e o último `.bak`
  válido é restaurado em vez de zerar o histórico.
- **Erros do GitHub:** 429 → HTTP 429 com `Retry-After`; 401 → HTTP 401 tipado; cache de
  branch não é mais envenenado por respostas transitórias; erro por item não derruba o lote.
- **Erros internos:** handlers globais devolvem JSON sanitizado `{"detail": ...}` em vez de
  texto puro, sem vazar detalhes técnicos.
- **CI:** validação sintática de todos os arquivos JS, testes de frontend e varredura de
  segredos mais precisa.

### Adicionado
- Testes de configuração (novos nomes + fallback legado), migração de estado, health com
  versão, `/api/auth`, progresso real de download, arquitetura em portas/casos de uso e
  frontend modular (`core.js`, `api.js`, `app.js`).

## [0.1.0-beta] — 2026-09-06

- Primeira versão pública: updater local de repositórios GitHub baixados em ZIP, com
  scan, detecção de owner/repo, check remoto, update com backup/rollback, bandeja no Linux
  e interface web sem build.
