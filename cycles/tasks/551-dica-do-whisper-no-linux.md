---
status: done
---
# 551 — a dica de instalar o whisper no Linux estava errada

## Objetivo
O aviso "falta o whisper-cli" mandava rodar `sudo dnf install whisper-cpp`.
Com o pacote instalado, o aviso continuava: no Fedora 45 o `whisper-cpp`
só traz a `libwhisper` e a `libggml`, sem o programa (`rpm -ql whisper-cpp`),
e nenhum pacote oferece `*/whisper-cli` (`dnf provides`).

## Critérios de aceite
- [x] A dica manda compilar o whisper.cpp e indicar o `build/bin/whisper-cli`, e diz por que o pacote não serve
- [x] O comentário de `transcricao.rs` não afirma mais que o Fedora empacota o programa

## Validação
- `cargo test -p anotadinho-voz -p anotadinho-cli`

## Não-objetivos
- Linkar a `libwhisper` direto (o motivo de ser programa externo continua: build cruzado pro Windows)
