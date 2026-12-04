# Ciclo 548 — voz: núcleo modular e CLI

Status: done

## Objetivo

Ditar no Anotadinho com um modelo gratuito e local de fala → texto, montado
em peças trocáveis pra o passo seguinte (um LLM pequeno que transforma a
fala em ações, e a resposta do agente lida em voz alta).

## Decisões (pesquisa feita por agentes dedicados)

- Transcrição: `whisper-cli` (whisper.cpp, MIT) como programa externo, no
  padrão dos agentes. Linkar o whisper.cpp exigiria compilar C++/CMake no
  build cruzado mingw, sem receita; o binário do Windows já vem pronto.
- Modelos baixados sob demanda: `small-q5_1` (190 MB, padrão),
  `large-v3-turbo-q5_0` (574 MB), `base` (148 MB, teste).
- Microfone pelo `cpal` (WASAPI no Windows, ALSA no Linux), igual pra
  janela, TUI e CLI; o getUserMedia do WebKitGTK é recusado calado.
- LLM pequeno: cliente de servidor compatível com a API da OpenAI
  (`llama-server`, Ollama), resposta presa a um esquema JSON de ações.

## Critérios de aceite

- [x] `crates/voz`: `Audio` (WAV, 16 kHz mono, silêncio), `captura`, `Transcritor` + `WhisperCli`, `Interprete` + `Literal` + `LlmLocal`, `Locutor` + `ComandoExterno`, `modelos` (catálogo e download), `Config` por máquina, `Ditado`
- [x] `localizar_programa` no núcleo (o `localizar_cli` pra qualquer nome)
- [x] `anotadinho-cli voz estado|modelos|baixar|microfones|configurar|gravar|transcrever|ditar`
- [x] Silêncio, whisper ausente e modelo não baixado viram frase que diz o que fazer

## Validação

- `cargo test --workspace`
- `cargo check -p anotadinho-voz -p anotadinho-cli --target x86_64-pc-windows-gnu`

## Não-objetivos

- Janela e TUI (ciclos seguintes)
- Executar as ações do LLM pequeno e ligar o locutor à conversa
