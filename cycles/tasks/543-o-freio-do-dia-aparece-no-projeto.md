---
id: "543"
titulo: "O cabeçalho do projeto diz quando o freio do dia segura a fila"
status: done
criado: 2026-10-27
autor: agente
prioridade: alta
depende_de: ["464", "522"]
estima_min: 45
---

# 543 — A tarefa pedida à meia-noite não começava, e a tela não dizia por quê

Relato: no app instalado, a tarefa 002 do projeto `plataforma-artesaos`
foi pra Executar e não começou. No disco: a tarefa foi movida às 00:13
(mtime), o vault não tem `guardas.json`, então vale o silêncio padrão
23:00–07:00 — a fila estava parada de propósito, pelo freio do dia.

O defeito é o silêncio da tela: o cabeçalho mostra o que segura a fila
(`avisos_do_projeto`: pausa, repositório, dependência), mas não o freio. O
aviso do freio vem do `avaliar_projetos`, e a janela só o mandava pro
console do navegador. O guia ainda dizia "o cabeçalho diz qual".

## Critérios de aceite

- [x] `handle_estado_do_projeto_em(vault, slug, agora)`: com tarefa
      esperando a fila (Executar ou no laço de revisão) e o freio parado,
      o primeiro aviso diz o motivo e onde mudar. Sem hora, como antes.
- [x] A janela, a TUI e o `projeto ver` (CLI) mandam a hora.
- [x] Teste no `ipc` (o caso do relato, 00:13; de dia, nada; sem tarefa
      esperando, nada) e cenário de harness com um silêncio que cobre a
      hora do teste.

## Comandos de validação

```bash
cargo test --workspace
node scripts/uitest/run.mjs "(543)"
python3 scripts/tui/tela.py --abrir "Meu primeiro projeto" --preparar prep530.sh
```
