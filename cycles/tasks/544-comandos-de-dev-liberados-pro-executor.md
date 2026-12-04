---
id: "544"
titulo: "O executor Claude Code roda os comandos de dev (npm, go, git, make…) sozinho; o resto do terminal continua negado"
status: done
criado: 2026-10-27
autor: agente
prioridade: alta
depende_de: ["521", "529"]
estima_min: 90
---

# 544 — "qualquer chamada do npm pede uma aprovação que não foi dada"

Relato: a tarefa 002 (`plataforma-artesaos`) rodou às 00:34 e terminou
bloqueada. Das três causas que o agente deu, duas eram do ambiente da
pessoa (o Go não instalado; `/home/elis/trabalho/youstore` vazio e sem
git), e uma era do app: no `-p`, o Claude Code nega todo comando de
terminal que não é só leitura, e `--permission-mode acceptEdits` só
libera edição. O executor não conseguia instalar dependência, compilar,
rodar teste nem `git init`.

Medido em 2026-10-27 (`claude -p --permission-mode acceptEdits`):

| Comando | Sem regra | `--allowedTools=Bash(npm:*),Bash(git:*)` |
|---|---|---|
| `npm view left-pad version` | NEGADO | 1.3.0 |
| `git --version` | — | 2.56.0 |
| `curl -sI …` | — | NEGADO |
| `rm` dentro da pasta de trabalho | roda (é o `acceptEdits`) | roda |
| `rm` fora da pasta de trabalho | — | NEGADO, o arquivo ficou |

A pessoa escolheu "comandos de dev" (e não o terminal inteiro).

## Critérios de aceite

- [x] `ConfigProjeto.comandos`: a lista de programas que o executor roda
      sem perguntar; ausente = `COMANDOS_PADRAO` (npm, npx, node, pnpm,
      yarn, go, gofmt, git, make, cargo, python3, pytest, uv, mkdir). O
      programa do comando de verificação entra sempre.
- [x] A tarefa reservada leva a lista (`TrabalhoDeTarefa.comandos`), só
      pro EXECUTOR; o revisor continua sem terminal.
- [x] `Adaptador::com_comandos` vira UM argumento,
      `--allowedTools=Bash(npm:*),Bash(go:*),…`, só no dialeto do Claude
      Code (`--mcp-config`) e só em perfil que escreve. TUI e janela
      aplicam depois do `escolher`.
- [x] Nome de programa com espaço, `(`, `)`, `,` ou `*` é descartado: a
      regra é montada por concatenação, e um nome assim abriria outra.

## Comandos de validação

```bash
cargo test --workspace
python3 scripts/tui/piloto-projeto.py --revisor
```

## Não-objetivos

- Editar a lista na tela: por enquanto, `projetos.json`
  (`"comandos": ["npm", "go"]`). A tela entra com o próximo ciclo de UI.
