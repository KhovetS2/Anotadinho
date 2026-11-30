# Ciclo 538 — trocar o número de uma tarefa

Status: done

## Objetivo

Poder alterar o número de uma tarefa de projeto, pela pessoa (janela e TUI) e
pelos modelos (CLI e MCP), sem soltar o que depende dele.

## Critérios de aceite

- [x] Janela: o número nos detalhes da tarefa vira campo; vazio usa o próximo livre
- [x] TUI: "Número" no menu de detalhes (`v`)
- [x] CLI `tarefa renumerar` e MCP `propor_renumeracao`, por proposta
- [x] Conversas, `depende:`, links e propostas pendentes acompanham
- [x] Com tarefas gêmeas, cada coisa fica com a dona; o ambíguo vira aviso
- [x] Lote de mudanças de lugar aplica (antes era sempre recusado)
- [x] Aplicar uma mudança não desfaz edição feita depois da proposta

## Validação

- `cargo test --workspace`
- `cargo check` pro Windows
- `node scripts/uitest/run.mjs "(538)"` e `projeto`

## Não-objetivos

- Renumerar sprints
- Atualizar abas já abertas no caminho antigo
- Renomear branch git já criado
