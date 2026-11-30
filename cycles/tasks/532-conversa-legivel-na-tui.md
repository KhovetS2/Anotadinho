---
id: "532"
titulo: "TUI, conversa: rolar dentro das respostas e markdown desenhado (tabelas, código, listas)"
status: done
criado: 2026-11-29
autor: agente
prioridade: alta
depende_de: []
estima_min: 75
---

# 532 — conversa legível na TUI

Relato da pessoa: nas conversas não dá pra rolar a resposta pra ler a
mensagem inteira, e o markdown não é formatado; as tabelas saem quebradas
e a resposta fica impossível de entender.

## Critérios de aceite

- [x] Resposta mais alta que o painel é lida até o fim com `j`/`k`,
      `PageDown`/`PageUp` e a roda do mouse.
- [x] A roda rola também enquanto se escreve.
- [x] Com conteúdo fora da vista, a borda diz quantas linhas há acima e
      abaixo.
- [x] Tabela markdown vira grade, inclusive colada num parágrafo, com
      negrito/código dentro da célula e sem cortar texto (a célula quebra).
- [x] Tabela que não cabe vira uma ficha por linha.
- [x] Bloco de código mantém o recuo.
- [x] Emoji e caractere largo não desalinham a caixa.

## Comandos de validação

```bash
cargo test --workspace
cargo check -p anotadinho-tui --target x86_64-pc-windows-gnu
```

E a TUI num pty, dirigida por teclas.

## Não-objetivos

- Tabela na janela e na página da TUI.
- Tabela sem `|` no começo da linha.
- Visual novo da conversa (plano do redesign).
