# Ciclo 550 — ditado por voz na TUI

Status: done

## Objetivo

Ditar na TUI com o núcleo de voz do ciclo 548: falar e ver o texto entrar
na página ou no campo da conversa.

## Critérios de aceite

- [x] "Voz: ditar (começa/para)": grava (aviso com segundos e volume), e a segunda vez transcreve numa thread
- [x] Conversa aberta: o texto soma ao rascunho, sem mandar; senão, entra no editor (no cursor, se um bloco está em edição; senão como bloco novo depois do bloco do cursor), como edição normal (fica pendente até o Ctrl+S)
- [x] O registro de copiar/colar da pessoa não é perdido
- [x] Ações de um LLM configurado aparecem no aviso (executar fica pra depois)
- [x] "Voz: estado" e "Voz: baixar o modelo" (em fundo, progresso em MB)
- [x] Falta de whisper/modelo é dita ANTES de gravar
- [x] Costura `ANOTADINHO_VOZ_WAV` pro pty, que não tem microfone

## Validação

- `cargo test -p anotadinho-tui`
- `python3 scripts/tui/piloto-voz.py`
- `cargo check -p anotadinho-tui --target x86_64-pc-windows-gnu`

## Não-objetivos

- Executar as ações do intérprete; ler a resposta em voz alta
- Atalho de tecla (por ora, só a barra de comandos)
