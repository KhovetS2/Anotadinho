# Ciclo 541 — sincronização na rede local, na janela

Status: done

## Objetivo

Parear e sincronizar pela janela, sem terminal.

## Critérios de aceite

- [x] Atalho "Sincronização" na lateral, que abre a página `type: sincronizacao`
- [x] Ligar o atendimento (e o anúncio); escolha guardada no vault, volta ao reabrir
- [x] Gerar código e parear com endereço + código; máquinas vistas na rede preenchem o endereço
- [x] Pares com "na rede", última sincronização, Sincronizar e Esquecer
- [x] Sincronizar sozinho com os pares por perto (opcional)
- [x] Cópias de conflito listadas e abríveis
- [x] Rede fora da thread da janela

## Validação

- `cargo test --workspace`, `cd ui && cargo test`
- `cargo check --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu`
- Harness completo, com o cenário (541): tela + CLI pareando e sincronizando nos dois sentidos

## Não-objetivos

- Indicador de sincronização na barra do topo
- Escolher pastas pra não sincronizar
