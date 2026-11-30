---
id: "534"
titulo: "Nada de número ou nome repetido: tarefas, sprints, conversas, artefatos e propostas"
status: done
criado: 2026-11-30
autor: agente
prioridade: alta
depende_de: []
estima_min: 75
---

# 534 — colisão de números e nomes

Relato da pessoa: o agente sugere 3 tarefas, todas vêm com o mesmo número,
e depois isso causa conflito na implementação e nos chats. Pediu pra
procurar conflitos semelhantes.

## Causa

O número saía dos arquivos do disco; proposta pendente não contava. A
conversa da tarefa é `tarefa-NNN.md`, então número igual é chat igual.

## Critérios de aceite

- [x] Tarefas e sprints propostas em sequência recebem números diferentes.
- [x] Criar à mão não reusa o número de uma proposta pendente.
- [x] Aplicar proposta antiga com número já ocupado renumera.
- [x] O projeto avisa sobre números já repetidos no vault.
- [x] Conversa, artefato da conversa e contexto novos nunca sobrescrevem.
- [x] Duas propostas pro mesmo alvo no mesmo segundo sobrevivem.

## Comandos de validação

```bash
cargo test --workspace
cd ui && trunk build
cargo build --manifest-path src-tauri/Cargo.toml
node scripts/uitest/run.mjs
```

## Não-objetivos

- Renumerar sozinho o que já está repetido no vault.
- Duas propostas "Substituir" pendentes na mesma página (a segunda
  aplicada passa por cima da primeira): muda o que é aplicar, é decisão
  da pessoa.
