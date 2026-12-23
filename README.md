# Anotadinho

Editor de notas Markdown, offline-first, feito em Rust (Tauri 2 + Yew/WASM),
que também organiza o trabalho com agentes de IA (Claude Code, Codex, Kimi
Code, opencode, aider).

As notas são arquivos `.md` legíveis num vault, no espírito de
[Obsidian](https://obsidian.md/) e [Logseq](https://logseq.com/). A diferença
está no que acontece quando um agente entra no vault: **ele não grava, ele
propõe.** Toda mudança chega como um diff, e a pessoa aceita, edita ou recusa,
trecho por trecho.

![Uma proposta do agente esperando revisão, com o diff por trechos](docs/img/propostas.png)

## Por que existe

Agente de IA dizer "concluído" não quer dizer que está pronto. O Anotadinho
põe um processo em volta do agente:

- **Tarefas com critérios de aceite**, num quadro com etapas (Ideia →
  Detalhando → Pronta → Executar → Revisão → Feita). Só a pessoa move uma
  tarefa para a fila.
- **Executor e revisor.** Um agente executa a tarefa no repositório do código;
  outro só lê o resultado e julga contra os critérios, com até 3 rodadas de
  ajuste. A palavra final é da pessoa.
- **Verificação de verdade.** Um comando (`cargo test`, `npm test`…) roda
  depois do agente: se falhar, a tarefa vai para Bloqueada com a saída, e a
  próxima rodada lê isso.
- **Base de problemas do projeto.** O revisor anota o erro que se repete, e
  essa lista entra no contexto das tarefas seguintes.
- **Números por papel.** Quanto executor e revisor rodaram, quanto tempo
  levaram, quantos tokens gastaram e quantas tarefas passaram de primeira.

### Em uso real

O Anotadinho conduziu a construção de uma plataforma de e-commerce para
artesãos (Go, Astro, React, Postgres): 93 tarefas passaram pelo revisor, 60
foram aprovadas de primeira e 27 só depois de ajuste. A base de problemas
desse projeto chegou a 33 erros recorrentes documentados, como "teste que
simula a falha do jeito que a solução já supõe" e "transição de estado manual
que quebra um caminho automático".

## Três portas para o mesmo vault

| Porta | O que é |
|---|---|
| **Janela** | App desktop (Tauri 2 + Yew/WASM), Linux e Windows |
| **TUI** (`anotadinho-tui`) | O vault inteiro no terminal, com o quadro de projeto, a conversa e a revisão |
| **CLI** (`anotadinho-cli`) | Acesso headless para agentes e scripts, e servidor **MCP** por stdio (`anotadinho-cli mcp`) |

![A TUI](docs/img/tui.png)

## Blocos interativos dentro da nota

Qualquer página pode conter blocos escritos como `{{ type: "X" }} … {{ /X }}`,
uma sintaxe que não existe em CommonMark e por isso nunca colide com o
markdown normal. O conteúdo fica em YAML legível dentro do próprio `.md`.

| Tipo | O que é |
|---|---|
| `kanban` | board com colunas, cards, checklist e anexos |
| `calendar` | eventos por data, com visões de mês, semana e dia |
| `table` | tabela com colunas tipadas (select, data, número, link de página…) |
| `query` | lista viva de páginas filtradas por pasta, tag ou propriedade |
| `timeline` | cronograma de barras por intervalo de datas |
| `gallery` | grade de imagens do vault com lightbox |
| `callout` | caixa de destaque colapsável |
| `columns` | painéis de markdown lado a lado |
| `actions` | botões que criam páginas de template, abrem páginas e gravam propriedades |
| `fluxo` | a etapa de uma spec ou proposta |

![Blocos kanban e calendário dentro de uma nota](docs/img/blocos.png)

## Outros recursos

- Busca full-text (SQLite FTS5), backlinks, wikilinks e transclusão de bloco
- Sincronização na rede local entre máquinas, sem servidor; conflito vira
  proposta, revisável trecho a trecho
- Ditado por voz com whisper.cpp, local
- Histórico de página e status pelo git
- Atalhos de teclado em tudo, incluindo modo vim
- Suíte de avaliação do agente (`anotadinho-cli avaliar`): mede se o
  arranjo de prompt, permissões e ferramentas faz o agente acertar

## Stack

| Camada | Tecnologia |
|---|---|
| Runtime | Tauri 2.x |
| Núcleo | Rust, workspace com 8 crates |
| UI | Yew 0.21 (WASM) |
| TUI | ratatui |
| Armazenamento | Markdown + frontmatter YAML |
| Testes | `cargo test --workspace` (mais de 1.600 testes) e um harness de UI que dirige o app de verdade |

```
crates/
├── core/     modelo de blocos, markdown, embeds, consulta, fluxo, agente
├── vault/    I/O de arquivos, watcher, locks
├── search/   full-text (FTS5)
├── ipc/      comandos expostos à UI
├── cli/      anotadinho-cli e o servidor MCP
├── tui/      anotadinho-tui
├── sync/     sincronização na rede local
└── voz/      microfone, whisper e ditado
ui/           frontend Yew (WASM)
src-tauri/    entry point do app
cycles/       uma tarefa e um status por ciclo de desenvolvimento
docs/         arquitetura e design system
```

## Desenvolvimento

```bash
git clone https://github.com/KhovetS2/Anotadinho.git
cd Anotadinho

cargo tauri dev            # a janela, em modo dev
./scripts/tui.sh           # a TUI, recompilando ao salvar
cargo build -p anotadinho-cli

cargo test --workspace     # testes
cargo tauri build          # build de release
```

## Como o projeto evolui

Por **ciclos**, não por commits avulsos: cada um lê uma tarefa em
`cycles/tasks/`, implementa, roda os testes, confere os critérios e registra
o resultado em `cycles/status/`. São mais de 550 ciclos desde agosto de 2026,
boa parte feita com agentes, e o próprio Anotadinho é o painel desse
desenvolvimento (`VaultAnotadinho/`). Detalhes em
[`cycles/README.md`](cycles/README.md) e em [`AGENTS.md`](AGENTS.md).

## Licença

GPL-3.0-or-later — ver [`LICENSE`](LICENSE).
