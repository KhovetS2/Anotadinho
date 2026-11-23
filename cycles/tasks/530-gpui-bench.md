---
id: "530"
titulo: "Protótipo GPUI pra comparar desempenho com o app Tauri/Yew"
status: done
criado: 2026-11-23
autor: agente
prioridade: media
---

# 530 — GPUI como régua de desempenho

Escopo assumido (pessoa não escolheu entre protótipo e réplica; fiz o
protótipo, que era a recomendação): lista virtualizada sobre `core`/`vault`,
não um editor. Sem spec/proposta no vault — descartável, não toca `ui/`.

## Critérios de aceite

- [x] `crates/gpui-bench` compila em release, fora do workspace.
- [x] `--auto` imprime JSON com primeiro frame, tecla, scroll e RSS.
- [x] Medida validada contra o erro conhecido (vsync cravado em 16,68 ms).
- [x] Mesma pergunta medida no app Tauri (`run.mjs --estresse`) (8/9).
- [x] Tabela lado a lado 100 / 1200 / 5000 blocos.
