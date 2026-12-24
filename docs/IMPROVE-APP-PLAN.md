# Improve App Plan

## Context

**RepoRefresh (AllDown)** — updater local de repos GitHub baixados em ZIP. SPA vanilla sem build,
servidor FastAPI em `127.0.0.1`, design system próprio que replica `opencode.ai/console`
(`STYLEGUIDE.md` é a fonte de verdade). Pensado para publicação (repo + README públicos em inglês/pt);
hoje o usuário é o autor; o público ao publicar são devs que mantêm cópias locais de repos baixados
em ZIP e querem saber o que desatualizou.

**Intake (2026-11-03)**

- Dor principal: visual/hierarquia ("não parece profissional/claro").
- Evidência: só a sensação do autor. Sem analytics, gravações ou tickets.
- Liberdade de redesign: **refinar dentro do sistema atual**. Adições ao design system só com
  justificativa registrada (padrão do projeto: ajustes de contraste já documentados).
- Sem superfícies de venda/upsell (app local, sem monetização).
- Resultado desejado: código refatorado + relatório em `docs/`.
- App com superfície de browser; sem queixa de lentidão medida.

## Phase Status

| Phase | Skill | Status | Artifact | Date |
|---|---|---|---|---|
| 1 | jobs-to-be-done | done 2026-11-03 | CUSTOMER.md | 2026-11-03 |
| 2 | ux-heuristics | pending | DESIGN.md, EXPERIMENTS.md | |
| 3 | design-everyday-things | pending | DESIGN.md, EXPERIMENTS.md | |
| 4 | refactoring-ui | pending | DESIGN.md, EXPERIMENTS.md | |
| 5 | microinteractions | pending | DESIGN.md, EXPERIMENTS.md | |
| 6 | made-to-stick | pending | POSITIONING.md, EXPERIMENTS.md | |
| 7 | influence-psychology | skipped: sem superfícies de venda/upsell (app local, sem monetização) | — | 2026-11-03 |
| 8 | high-perf-browser | deferred: sem evidência de lentidão; caminho crítico ~38 KB gzip (medido), immutable+gzip no servidor; INP/CLS não medidos | — | 2026-11-03 |
| 9 | steve-jobs-design-review | pending | PRODUCT.md, DESIGN.md, EXPERIMENTS.md | |

Statuses: pending · in-progress · awaiting-evidence · done · deferred: <reason> · skipped: <reason>

## Key Decisions

| Date | Phase | Decision | Rationale |
|---|---|---|---|
| 2026-11-03 | Intake | Redesign dentro do sistema atual | STYLEGUIDE.md é a fonte de verdade; o projeto existe para replicar o console |
| 2026-11-03 | Intake | Fase 7 skipped | Sem paywall/upsell/trial; onestidade já é pré-condição da Fase 9 |
| 2026-11-03 | Intake | Fase 8 deferred | Sem evidência de lentidão; medir se o uso real reclamar |
| 2026-11-03 | Fase 1 | Job statement reorientado para visibilidade/diagnóstico | Decisão do autor: a troca é consequência; o job é "ver o que está desatualizado e por quê" |
| 2026-11-03 | Fase 1 | Dimensão mais sub-entregue = Funcional; fracasso típico = Big Hire | Decisão do autor |

## Next Actions

- [ ] Fase 1 — re-ancorar o job (gate, ~15 min)
- [ ] Fases 2 e 3 — heurísticas e erros (alimentam tudo)
- [ ] Fase 4 — refactoring-ui (o coração do pedido: visual/hierarquia)
- [ ] Fases 5, 6, 9 — microinterações, copy, revisão final
