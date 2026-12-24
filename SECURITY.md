# Segurança

## Versões suportadas

| Versão | Suporte |
|---|---|
| 1.0.x | ✅ |
| < 1.0 | ❌ (atualize para a 1.0.x) |

## Reportando uma vulnerabilidade

Não abra uma issue pública para vulnerabilidades. Use
[GitHub Security Advisories](https://github.com/yanhenrique-dev/GithubRepo-sync/security/advisories/new)
ou fale em privado com o mantenedor (`@yanhenrique-dev`).

Inclua: descrição, impacto, passos para reproduzir e, se possível, uma sugestão de correção.

## Modelo de segurança

- **Local por padrão.** O servidor escuta em `127.0.0.1` e o middleware rejeita Host
  header e cliente fora do loopback.
- **Modo remoto explícito.** `GHREPOSYNC_ALLOW_REMOTE=1` exige um
  `GHREPOSYNC_REMOTE_TOKEN` forte (16+ caracteres) e autentica todas as rotas `/api/*`
  por Bearer, header `X-Ghreposync-Token` ou cookie HttpOnly emitido em `POST /api/auth`.
- **Token do GitHub** fica apenas no `.env` local (permissão 0600), nunca é logado nem
  devolvido pela API.
- **Operações destrutivas** usam troca atômica no mesmo filesystem, journal com fsync,
  backup `.bak`, limites de tamanho, proteção Zip-Slip e bloqueio de hosts/IPs privados
  no download.
- **Estado local** usa escrita atômica, backup `.bak`, quarentena de JSON corrompido e
  rejeita symlinks.

Mantenha dependências atualizadas (`requirements.txt` é pinado) e nunca exponha a API
diretamente na internet pública sem colocar um proxy HTTPS na frente.
