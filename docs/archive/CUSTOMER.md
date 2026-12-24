# Customer

## Job Statement

> When I keep a folder of local copies of GitHub repositories, I want to know at a glance
> which ones drifted from their upstream and why, so I can decide what to update without
> inspecting each one by hand.

(Confirmado pelo autor em 2026-11-03: foco em visibilidade/diagnóstico; a troca de conteúdo
é consequência, não o job em si. Não menciona o produto nem a mecânica de ZIP como premissa,
embora o app hoje seja otimizado para cópias via ZIP.)

## Job Dimensions

| Dimensão | O que a pessoa quer | Quão entregue hoje | Nota de sub-entrega |
|---|---|---|---|
| Functional | É óbvio quais cópias estão atrás e por quê; dá pra agir só sobre elas | **pior das três (decisão do autor)** | A fila "Para revisar" existe, mas a leitura ainda exige escanear tabela + hints pequenos; falta uma visão agregada "o que mudou / desde quando" |
| Emotional | Tranquilidade: saber que as cópias estão fiéis; confiança na troca | parcial | Backup/reversão existem e reduzem ansiedade; a mensagem de conclusão ("atualizado. 1,2 MB · 3,4 MB/s") é técnica e não fecha loop emocional |
| Social | Ser o dev cujas ferramentas são fiéis; publicar algo que respeita fluxo sem julgamento | fraco | README vende a mecânica ("ZIP, backup, reversão"), não o status ("suas cópias estão fiéis"); nada fala para quem é |

## Big Hire vs Little Hire

- **Big Hire (primeira experiência):** o fracasso típico do app hoje, segundo o autor. Quem chega do
  repo/README público entende a mecânica, mas não entende rápido (a) para quem o app é, (b) o que
  acontece com o trabalho local, (c) como instalar com confiança (token? pastas? permissões?).
- **Little Hire (uso repetido):** o app é usado por sessão de auditoria, não diariamente; o risco
  é virar "instalou, rodou uma vez, esqueceu". Falta âncora de retorno (ex.: badge/contagem "N
  desatualizados desde o último check" persistente).

## Competing Alternatives

| Alternativa | Por que é contratada | Fraqueza |
|---|---|---|
| `git clone` + `git pull` em tudo | O caminho óbvio e poderoso; histórico real | Exige workflow git (fetch/checkout/stash); perde a simplicidade "uma pasta com ZIPs"; não detecta dono sozinho |
| Não fazer nada (non-consumption) | Zero esforço; "se estiver velho eu vejo" | Cópias silenciosamente desatualizadas; bugs conhecidos; docs erradas |
| Scripts próprios (bash/PowerShell/Python) | Controle total; sem ferramenta nova | frágil, sem UI, sem backup/reversão, redescoberto a cada máquina |
| GitHub notifications / releases RSS | Sinal de "algo mudou" | Não diz qual pasta local corresponde nem se o seu conteúdo aplicado está atrás |
| Renovate/Dependabot | Automação real para ecossistemas suportados | Só funciona para manifests de dependências; não cobre repos arbitrários baixados como ZIP |
| Checar manualmente no navegador | Sem instalação | Escalar é impossível; erro humano; sem registro |

## Forces of Progress

- **Push:** pasta cheia de ZIPs extraídos, ninguém sabe o que é de quê; medo de atualizar e quebrar; "funciona na minha máquina" começando a mentir.
- **Pull:** uma tela que diz "estes 3 estão atrasados, estes 12 estão em dia"; troca com backup e desfazer; zero migração para git.
- **Anxiety:** "vai apagar meu trabalho local?", "preciso de conta GitHub/token?", "isso manda meus dados pra fora?"
- **Habit:** o fluxo manual atual já "é suficiente"; aversão a mais uma ferramenta local.

## Interview notes

Sem entrevistas formais (evidência declarada: sensação do autor, 2026-11-03). Qualquer refinamento
de contagem de uso ou churn deve ser coletado antes de mudança grande de escopo.
