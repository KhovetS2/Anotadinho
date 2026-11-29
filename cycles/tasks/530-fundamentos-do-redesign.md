---
id: "530"
titulo: "Redesign, fundamentos: paleta, tipografia, raios, elevação e o tema novo como padrão (janela e TUI)"
status: done
criado: 2026-11-29
autor: agente
prioridade: alta
depende_de: []
estima_min: 90
---

# 530 — fundamentos do redesign

Origem: `anotadinho-redesign-canvas.pdf` (design system, 12 telas da
janela, 20 da TUI). Decisões da pessoa em 2026-11-29: aplicar tudo,
inclusive as funções novas; a lateral ganha os atalhos fixos E mantém a
árvore; a paleta nova vira o padrão e os temas atuais continuam.

## Critérios de aceite

- [x] Temas `anotadinho` (padrão) e `anotadinho-claro` com as cores do PDF.
- [x] Tokens novos (`--bg-sidebar`, `--bg-inset`, `--bg-hover`,
      `--bg-active`, `--text-tertiary`, `--info`, `--accent-soft`,
      sombras, escala de texto) com valor em TODOS os temas.
- [x] Space Grotesk e JetBrains Mono vendorizadas (o app roda offline).
- [x] Raios 8/12/16/full.
- [x] O alternador sol/lua vai e volta entre o escuro e o claro novos.
- [x] Preferência de tema já gravada é respeitada.
- [x] A TUI oferece os dois temas e abre no novo.

## Plano dos ciclos seguintes

- 531 correção: clique nas abas e botão de fechar (pedido da pessoa)
- 532 casca: lateral (marca, busca, atalhos, árvore, status do agente,
  git), abas e controles da janela na mesma barra
- 533 componentes: botões, badges, campos, checkbox, toggle, kbd, cartões
- 534 editor: caminho, barra de formatação, título, tags e backlinks
- 535 tela Início (estatísticas, atalhos, recentes, agenda, fila)
- 536 vault picker com recentes
- 537 kanban (Quadro/Lista) e calendário
- 538 grafo (filtro, tipos, legenda, zoom)
- 539 conversa (cartão de proposta) e propostas
- 540 projeto, painel do agente, paleta e aparência
- 541+ TUI: casca e depois as telas

## Comandos de validação

```bash
cargo test --workspace
cd ui && trunk build
cargo build --manifest-path src-tauri/Cargo.toml
node scripts/uitest/run.mjs
```

## Não-objetivos

- Layout das telas (ciclos seguintes).
