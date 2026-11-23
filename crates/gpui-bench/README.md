# anotadinho-gpui-bench

Protótipo GPUI **só pra comparar desempenho** com o app Tauri/Yew. Não é o
editor: é uma lista virtualizada (`uniform_list`, altura fixa) sobre os
mesmos `core`/`vault`. Fora do workspace de propósito (o gpui puxa a árvore do
Zed).

```bash
cd crates/gpui-bench && cargo build --release
# WSLg: o backend Wayland do gpui panica com UnsupportedVersion; force X11.
env -u WAYLAND_DISPLAY ./target/release/anotadinho-gpui-bench --auto --blocos 1200
# página real do vault, repetida até N blocos:
... --auto --vault ../../VaultAnotadinho --pagina pages/x.md --blocos 1200
```

Imprime uma linha JSON: primeiro frame, p50/p95/max de tecla e de scroll, RSS.

## O que a medida é (e não é)

- tecla/scroll = `Window::draw` cronometrado à mão: construir + layout +
  pintar em CPU. **Sem `present`** (GPU/vsync). Não compare com latência
  fim-a-fim do navegador sem dizer isso.
- `on_next_frame` NÃO serve pra medir: roda antes do draw e devolve o
  intervalo do vsync (16,68 ms cravados).
- Altura de linha fixa, sem quebra de linha e sem contenteditable: o GPUI
  sai favorecido contra um editor completo. O comparativo mede o piso.
- Vulkan no WSL2 é `dzn` (D3D12), não conforme. Primeira execução tem
  primeiro frame inflado (~1,2 s, cache de shader).
- `vendor/xattr`: cópia do xattr 0.2.3 com `ENOATTR`→`ENODATA`; o libc
  0.2.191 tirou a constante do Linux e o `zed-async-tar` ainda usa o xattr 0.2.

## Comparativo (2026-11-23, WSLg, mesma máquina)

| | GPUI (`--auto`, 1200 blocos) | Tauri/Yew (`--estresse`, 1200 blocos) |
|---|---|---|
| tecla | 0,93 ms (draw, CPU) | ~40 ms (60 teclas em 2402 ms, fim-a-fim via harness) |
| scroll | 7,5 ms por salto (draw) | ~18 ms por salto (40 saltos em 725 ms) |
| abrir a página | 243 ms até o 1º frame | 4046 ms (inclui montar o cenário e esperar editável) |

**Não é maçã com maçã.** O lado GPUI mede só `Window::draw` em CPU, numa lista
de altura fixa sem editor; o lado web mede evento→DOM→layout→pintura pelo
WebKit, com o custo do próprio harness. Serve pra ordem de grandeza
(~40× na tecla), não pra prometer ganho de uma reescrita. Uma medição justa
exigiria o mesmo gesto nos dois lados com o editor real.
