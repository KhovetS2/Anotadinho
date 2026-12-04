---
id: "545"
titulo: "Kimi Code como agente configurado"
status: done
criado: 2026-11-01
autor: agente
prioridade: alta
depende_de: ["449", "527"]
estima_min: 60
---

# 545 — Kimi Code como agente configurado

O Anotadinho já aceita um executável qualquer, mas quem quer usar o Kimi
precisa conhecer e preencher toda a linha de comando. O formato
`stream-json` dele também não é o do Claude, Codex ou opencode: sem um
leitor para esse dialeto, a execução terminaria sem resposta.

Medido com o Kimi Code 2.4.1: `kimi -p {prompt} --output-format
stream-json` emite `role: assistant` com `content` de texto ou
`tool_calls`, e termina com `type: session.resume_hint` e `session_id`.
O `-p` exige o prompt como argumento; `--add-dir` e `--resume` existem.

## Critérios de aceite

- [x] O preset **Kimi Code** aparece nas preferências e nos seletores de
      agente, com o modelo padrão configurado no próprio Kimi CLI.
- [x] O preset executa `kimi -p {prompt} --output-format stream-json`,
      aceita pastas extras com `--add-dir` e continua sessão com
      `--resume`.
- [x] O `LeitorStream` entende as linhas medidas do Kimi: a última
      mensagem do assistente é a resposta, ferramentas viram progresso e
      o id da sessão fica disponível para a próxima pergunta.
- [x] Testes de unidade cobrem preset, dialeto e montagem da execução;
      cenário de harness cobre a escolha do preset na tela de agentes.
- [x] O guia do modo agêntico explica a instalação, o login e a seleção
      do modelo pelo Kimi CLI.

## Comandos de validação

```bash
cargo test --workspace
cd ui && trunk build
cargo build --manifest-path src-tauri/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu
cargo check -p anotadinho-tui -p anotadinho-cli --target x86_64-pc-windows-gnu
node scripts/uitest/run.mjs "(545)"
```

## Não-objetivos

- Gravar chave de API ou escolher um alias de modelo pelo Anotadinho:
  autenticação e modelo padrão continuam no Kimi CLI.
- Ligar o MCP automaticamente: o Kimi Code não tem uma opção de linha de
  comando equivalente a `--mcp-config`; o caminho pelo prompt continua.
- Entregar o prompt pelo stdin: o modo não interativo documentado exige
  o valor de `-p` como argumento.
