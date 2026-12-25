# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/);
versões seguem [SemVer](https://semver.org/lang/pt-BR/).

## [2.1.0] — 2026-12-25

### Mudado
- **Renomeado para RepoDeck** (antes GithubRepo-sync), versão `2.1.0`: a tag histórica `v2.0.0` permanece com os nomes antigos (`ghs-*`/`githubreposync`) e esta versão usa crates `repodeck-*`, binários `repodeck` e `repodeck-server`, pacotes Linux/macOS/Windows, app_id, título da janela, bandeja SNI, preferências XDG (`repodeck/ui.json`, com fallback `githubreposync/ui.json`) e variáveis canônicas `REPODECK_*` (com fallback legado `GHREPOSYNC_*`/`ALLDOWN_*`). O diretório de estado `.ghreposync/` e o código Python/JS da v1 permanecem preservados para compatibilidade e rollback.

### Corrigido
- **Backend/segurança:** nomes reservados como `.ghreposync` são rejeitados; `confine` rejeita symlink antes de canonicalizar; recuperação de journal preserva o swap se a restauração falhar; rollback grava journal; locks de estado/artefato passaram a ser entre processos (fs2); GET cross-site é bloqueado; `.env` é carregado do caminho exato; erros de JSON retornam `{"detail": ...}`; extração de links do GitHub exige host exato; `--port` valida faixa mesmo sobrescrevendo `.env`; valores entre aspas/`export` no `.env` são aceitos.
- **Desktop:** auto-scan ao abrir com pasta salva; switches Só-ZIP/Backup persistem só após sucesso, com busy e rollback visual; salvar/remover token usa busy e não disputa task; última checagem convertida para hora local; linhas e estado de check atualizados após update/rollback; erros de check viram aviso; busca também filtra a fila “Para revisar” e linhas de atenção não duplicam na tabela; sugestões assíncronas não vazam para outro item; Enter no caminho dispara scan; ícone do status segue o tom; lock de instância única em diretório privado com `O_NOFOLLOW` e erro de I/O distinguido de instância ativa.
- **CI/empacotamento:** workflow de release valida tag × versão e roda testes backend + dual-run antes de publicar; actions fixadas por SHA e Inno Setup por versão; testes do desktop no CI; `.deb` declara as bibliotecas nativas reais; gate local roda ruff, pyright e `node --check`; dual-run resolve caminhos relativos e compara o contrato de `/api/health`; v1 Python aceita `REPODECK_*`, `X-RepoDeck-Token` e `repodeck_remote` mantendo os legados.

## [2.0.0] — 2026-12-24

### Adicionado
- **App desktop nativo `githubreposync`** em Rust + GPUI Kit 1.1.0: telas Biblioteca (DataTable virtual, filtros, busca, fila Para revisar, mapa inline com sugestões), Atividade (log virtualizado com polling só na view ativa) e Preferências; tema claro/escuro, atalhos globais E/C com opt-out, i18n pt-BR, acessibilidade AccessKit e preferências em XDG.
- **Servidor Rust `githubreposync-server`** (Axum) compatível com a API HTTP v1 (`/api/*`), autenticação local/remota, headers de segurança e contrato JSON v1.
- **Paridade Python v1 × Rust v2** via dual-run (`scripts/dual_run/dual_run.py`): JSON normalizado, estado em disco, backups, rollback e leitura cruzada de estado nos dois sentidos.
- **Empacotamento multiplataforma**: Linux (`.tar.gz` + `.deb`), macOS (`.app`, `.tar.gz`, DMG/`.icns`), Windows (ZIP portátil + Inno Setup), com `release.yml` gerando artefatos dos 3 SOs e `SHA256SUMS.txt`.
- Bandeja SNI (Linux/KDE), instância única por lock de arquivo e gate local de cutover (`scripts/cutover_check.sh`).

### Mudado
- `master` passa a usar a v2.0.0 (Rust + GPUI Kit) como frontend oficial; o código/frontend Python/JS da v1.0.1 permanece como legado compatível no repositório (branch/tag `v1.x`) para rollback e será removido após 1–2 releases estáveis.
- Estado em disco, backups, journals e contrato HTTP continuam compatíveis com a v1.0.1.
- Guia de migração e rollback em `docs/MIGRATION-v2.md`.

### Corrigido
- Inclui todas as correções da 1.0.1 (recuperação de estado/.bak, migração `.alldown` em base somente-leitura, autenticação remota e cache de assets).
- Pacote `.deb`: versão SemVer com `~` calculada sem expansão de tilde do shell (`2.0.0-alpha.1` → `2.0.0~alpha.1`).

## [1.0.1] — 2026-12-24

### Corrigido
- **Estado corrompido:** após a quarentena, o `.bak` válido é restaurado no arquivo
  principal (inclusive em leituras seguintes), evitando que um segundo load devolva
  vazio e o próximo save apague o histórico.
- **Migração em base somente-leitura:** se o rename `.alldown` → `.ghreposync` falhar,
  a leitura continua usando o estado legado em vez de devolver vazio.
- **Modo remoto na bandeja:** a checagem de saúde do tray envia o token remoto quando
  `GHREPOSYNC_ALLOW_REMOTE=1`, evitando timeout falso na inicialização e na segunda instância.
- **Sessão remota legada:** cookie `alldown_remote` continua aceito, além dos headers legados.
- **401 local × login remoto:** o frontend só abre o prompt de token remoto quando o
  servidor informa modo remoto autenticável; 401 de token inválido do GitHub em modo local
  apenas mostra o erro real.
- **Cache de assets:** `?v=17` nos CSS/JS/fontes para não servir JS antigo como imutável.
- **localStorage:** `storeGet` devolve preferência legada mesmo quando a gravação da chave
  nova falha (armazenamento somente-leitura/cota cheia).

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
