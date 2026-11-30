# Ciclo 537 — propostas por trechos, somadas por página

Status: done

## Objetivo

Três mudanças pedidas pelo modelo no mesmo arquivo têm que entrar as três.
Antes cada proposta levava a página inteira, escrita sobre a mesma foto do
disco, e aplicar uma apagava a outra.

## Critérios de aceite

- [x] Proposta por trechos (`antigo` → `novo`) no CLI e no MCP
- [x] Pedidos pra mesma página se somam numa proposta só
- [x] Mesmo trecho mudado de dois jeitos é recusado, com `refazer` como saída
- [x] Página mudada depois da proposta: mescla ao revisar e aplicar; conflito não grava
- [x] Pedidos simultâneos não se perdem

## Validação

- `cargo test --workspace`
- `cargo check` pro Windows (tui, cli, src-tauri)
- `node scripts/uitest/run.mjs ropost`

## Não-objetivos

- Tela de propostas não ganha indicação nova de "unida" (o motivo junta os dois)
- Lotes de nomes diferentes continuam decisões separadas
