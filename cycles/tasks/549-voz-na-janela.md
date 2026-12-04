# Ciclo 549 — voz na janela

Status: done

## Objetivo

Ditar na conversa pela janela, com a configuração da voz ao alcance.

## Critérios de aceite

- [x] Comandos `voz_painel`, `voz_configurar`, `voz_gravar`, `voz_parar`, `voz_cancelar`, `voz_baixar` (microfone gravado no Rust; download em fundo com progresso)
- [x] `BotaoDeVoz` no compositor da conversa: grava (tempo e volume), transcreve, e o texto entra no rascunho somado ao que já estava
- [x] Gravar é recusado ANTES de abrir o microfone se falta whisper ou modelo, com a frase do que fazer e o atalho "Configurar voz"
- [x] `VozModal`: estado, programa, idioma, microfone, modelos (baixar, escolher), intérprete opcional; pela paleta também
- [x] Ícone `mic`; CSS só com tokens

## Validação

- harness: cenário "voz: …" (549)
- `cd ui && cargo test`; `cargo check` Windows do `src-tauri`
- geometria do DOM no app de verdade (o plugin não captura tela no Linux)

## Não-objetivos

- Ditar no editor (inserir no cursor) — fica pra um ciclo próprio
- Executar ações do intérprete (criar/mover tarefa) e ouvir a resposta
