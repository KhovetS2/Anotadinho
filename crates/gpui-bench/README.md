# anotadinho-gpui-bench

Fatia do Anotadinho em GPUI **só pra comparar desempenho** com o app Tauri/Yew.
Fora do workspace de propósito (o gpui puxa a árvore do Zed).

```bash
cd crates/gpui-bench && cargo build --release && cargo test --release
# WSLg: o backend Wayland do gpui panica com UnsupportedVersion; force X11.
env -u WAYLAND_DISPLAY ./target/release/anotadinho-gpui-bench --auto          # bateria
env -u WAYLAND_DISPLAY ./target/release/anotadinho-gpui-bench                 # janela, pra digitar
env -u WAYLAND_DISPLAY ./target/release/anotadinho-gpui-bench --auto --sabotar # TEM que reprovar
```

## O que está implementado (e o que não está)

Esta é a lista que decide quanto vale o comparativo. O app tem muito mais.

| | GPUI | Notas |
|---|---|---|
| Modelo (`Page`/`Block`, `MarkdownCodec`) | ✅ o mesmo do app | frontmatter, ids, serialize |
| Lista de altura variável, texto que quebra linha | ✅ `list` | |
| Tipos de bloco | ✅ título, lista, tarefa, citação, código, nota | |
| Marcas inline (`inline::trechos`) | ✅ negrito, itálico, tachado, código, link/wikilink | cores da paleta não |
| Editar: digitar, Backspace/Delete, Enter divide, juntar, setas, Home/End | ✅ | cima/baixo andam de **bloco**, não de linha visual |
| Seleção por blocos (Shift+↑/↓) | ✅ | seleção de texto atravessando blocos: não |
| Salvar (recompor markdown + gravar) | ✅ mesmo codec do app | |
| Desfazer/refazer, IME, copiar/colar, arrastar | ❌ | |
| Embeds (tabela, consulta, kanban, diagrama), imagens | ❌ | os cenários de tabela/consulta do `--estresse` ficam sem par |
| Abas, painéis, busca, modo vim, navegação por teclado | ❌ | |
| Caret desenhado como glifo `▏` no texto cru do bloco em edição | ⚠️ | o app mostra marcadores ao entrar no bloco; aqui o bloco focado vira fonte cru |

## Como cada número é medido

- A tecla entra por `Window::dispatch_keystroke` (dispatch tree → handler →
  modelo), depois um `Window::draw` **cronometrado à mão**: construir +
  layout + pintar em CPU. **Sem `present`** (GPU/vsync).
- `on_next_frame` NÃO serve pra medir: roda no início do frame seguinte,
  antes do draw, e devolve o intervalo do vsync (16,68 ms cravados).
- Todo cenário confere o EFEITO (texto entrou, N blocos selecionados, a
  lista desenhou itens) e `--sabotar` prova que a conferência reprova.
  Rolar e salvar não dependem de tecla e não são cobertos pela sabotagem.
- "1200 blocos" é o mesmo markdown do `--estresse` (`corpoGrande`), mas o
  parser do `core` separa cada `- item` em bloco: são 1600 blocos no modelo.
- Salvar cresce 38 KB → 100 KB: é o `serialize` real gravando `id::` por bloco.
- Vulkan no WSL2 é `dzn` (D3D12), não conforme. Boot do processo ~250 ms.
- `vendor/xattr`: cópia do xattr 0.2.3 com `ENOATTR`→`ENODATA`; o libc
  0.2.191 tirou a constante do Linux e o `zed-async-tar` ainda usa o xattr 0.2.

## Resultado (2026-11-23, WSLg, mesma máquina, 2 rodadas estáveis)

| Cenário | GPUI | Tauri/Yew (`--estresse`) | Comparável? |
|---|---|---|---|
| 60 teclas no último bloco | 75 ms (p50 1,1 ms/tecla) | 2402 ms (~40 ms/tecla) | em parte: o web mede `execCommand` síncrono **sem** esperar a pintura; o GPUI mede dispatch **+** draw. Isso é pessimista pro GPUI |
| Rolar 40 saltos | 144 ms (3,6 ms/salto) | 725 ms (~18 ms/salto) | em parte: o web força layout, não pintura |
| Digitar numa linha de 200 mil caracteres | **~615 ms/tecla** | **110 ms** (1 inserção) | sim, e **o GPUI perde ~5×**: ele reformata o texto inteiro a cada frame |
| Estender seleção 300 blocos | 219 ms | ❌ estoura 10 s no harness (falha anterior a este ciclo) | não há número web |
| Salvar 1200 blocos | 0,4 ms | 2500 ms | **não**: o web é um `PAUSA(2500)` fixo no cenário, não uma medida |
| Abrir a página | 1,4 ms numa janela aberta; boot do processo ~250 ms | 4046 ms | **não**: o web inclui montar o cenário e esperar o app |
| RSS | 140 MB | não medido neste ciclo | |

Leitura honesta: com a fatia implementada, o GPUI é ordens de grandeza mais
rápido em **digitar e rolar numa página grande de blocos curtos** e **pior no
caso patológico de uma linha gigante**. Isso não diz quanto o app ficaria
mais rápido reescrito: os embeds, o desfazer e o resto do app não existem
aqui, e é lá que o custo costuma morar.
