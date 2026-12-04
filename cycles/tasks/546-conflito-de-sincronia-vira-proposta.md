# Ciclo 546 — conflito de sincronização vira proposta

Status: done

## Objetivo

Quando as duas máquinas mudam o mesmo trecho de uma nota, a pessoa decide
trecho a trecho, no mesmo diff das propostas, em vez de juntar à mão uma
cópia "(conflito de …)".

## Critérios de aceite

- [x] O que não disputa lugar entra sozinho; a página fica com a versão desta máquina só nos trechos disputados
- [x] Uma proposta na fila leva a versão da outra máquina nesses trechos, com aplicação parcial
- [x] A proposta chega às duas máquinas na mesma sincronização
- [x] Sem base comum (primeira sincronização), a proposta é a página inteira de lá
- [x] Binário e texto ilegível continuam virando cópia ao lado
- [x] Janela e CLI mostram o conflito como proposta e levam à revisão

## Validação

- `cargo test --workspace`
- teste de rede com conflito: página, proposta e base nos dois lados
- harness do cenário de sincronização

## Não-objetivos

- Conflito de `.jsonl` (já é união de linhas)
- Mudar a tela de propostas
