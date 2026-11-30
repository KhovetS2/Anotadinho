---
id: "536"
titulo: "Projeto: clicar no cartão da tarefa abre o preview; a página abre pelo ícone dele"
status: done
criado: 2026-11-30
autor: agente
prioridade: media
depende_de: []
estima_min: 20
---

# 536 — clique no cartão abre o preview

Pedido da pessoa: no kanban do projeto, clicar no cartão abre o mesmo
preview do botão "…", e dali um ícone leva à página.

## Critérios de aceite

- [x] Clicar em qualquer ponto do cartão (fora dos botões) abre o preview.
- [x] Os botões e o seletor do cartão continuam fazendo o que faziam.
- [x] O ícone do preview abre a página da tarefa.
- [x] Arrastar o cartão continua movendo.

## Comandos de validação

```bash
cd ui && trunk build
node scripts/uitest/run.mjs
```

## Não-objetivos

- O quadro da TUI.
- O kanban comum (embed), que já abre o próprio detalhe.
