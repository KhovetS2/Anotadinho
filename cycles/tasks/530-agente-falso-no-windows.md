---
id: "530"
titulo: "Agente de mentira no Windows: par .cmd/.ps1 e o teste escolhe o script pelo sistema"
status: done
criado: 2026-11-23
autor: agente
prioridade: media
depende_de: ["202", "449"]
estima_min: 60
---

# 530 — `cargo test --workspace` verde no Windows

Quatro testes falhavam no Windows com `os error 193` ("não é um
aplicativo Win32 válido"): executavam `scripts/uitest/agente-falso.sh`
direto, e o Windows não executa shebang. Não era defeito do produto —
`resolver_executavel` só acha executáveis — e sim fixture só de Unix.

## Critérios de aceite

- [x] `scripts/uitest/agente-falso.cmd` (delega) + `agente-falso.ps1`
      (lógica), cobrindo os modos que o `cargo test` usa: `--responder`,
      `--args`, `--mudo`, `--falhar`, `--stream`, `--aider`, `--propor`.
- [x] Os testes escolhem o script pelo sistema: `script_do_agente_falso(windows)`
      recebe o sistema por PARÂMETRO, e há teste dos dois ramos (e de que os
      dois arquivos existem).
- [x] `avaliar` ganha `--prompt-por-stdin`: a biblioteca padrão recusa
      argumento com quebra de linha pra `.cmd`, e todo prompt da suíte tem.
- [x] `cargo test --workspace` verde no Windows.

## Não-objetivos

- Portar os outros modos (`--devagar`, `--codex`, `--tarefa-saas`, ...):
  só a suíte de UI e o piloto da TUI os usam, e eles rodam o `.sh`.

## Validação

```bash
cargo test --workspace
```
