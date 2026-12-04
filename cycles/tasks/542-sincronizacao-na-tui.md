# Ciclo 542 — sincronização na rede local, na TUI

Status: done

## Objetivo

Os mesmos gestos da janela pela barra de comandos da TUI.

## Critérios de aceite

- [x] "Sincronizar: agora / gerar código / parear… / atender na rede / ver pares"
- [x] Mesma configuração da janela (`.anotadinho/sync/config.json`); liga sozinha ao abrir o vault
- [x] O endereço anunciado entra na lista de pares

## Validação

- `cargo test -p anotadinho-tui`
- TUI num pty: código na tela, CLI pareando, sincronização nos dois sentidos
- `cargo check -p anotadinho-tui --target x86_64-pc-windows-gnu`

## Não-objetivos

- Sincronização automática na TUI
