---
id: "535"
titulo: "TUI: tela de escolher o vault no primeiro início"
status: done
criado: 2026-11-30
autor: agente
prioridade: media
depende_de: []
estima_min: 60
---

# 535 — escolha de vault na TUI

Pedido da pessoa: no primeiro início, não precisar informar o caminho por
parâmetro.

## Critérios de aceite

- [x] Sem `--vault` e sem último vault válido, abre a tela de escolha.
- [x] A tela abre uma pasta, cria um vault novo e lista os recentes.
- [x] Tab completa a pasta; `~` vale; colar um caminho funciona.
- [x] Com `--vault` ou último vault válido, tudo como antes.
- [x] Sem terminal, a mensagem de antes.

## Comandos de validação

```bash
cargo test --workspace
cargo check -p anotadinho-tui --target x86_64-pc-windows-gnu
```

E a TUI num pty com HOME vazio.

## Não-objetivos

- Clique do mouse na tela de escolha.
- Trocar a escolha de vault de dentro da TUI (já existe).
