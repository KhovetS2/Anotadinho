# Ciclo 540 — sincronização do vault na rede local (núcleo, protocolo e CLI)

Status: done

## Objetivo

Duas máquinas da mesma rede sincronizam o vault sem servidor no meio, sem
perder trabalho de nenhum dos lados.

## Critérios de aceite

- [x] Pareamento por código curto (SPAKE2), de uso único, com três tentativas
- [x] Sessão autenticada e cifrada com o segredo do par (HKDF + ChaCha20-Poly1305)
- [x] Reconciliação por base comum: quem mudou sozinho vence, mudança ganha de apagamento
- [x] `.md` divergente mescla em três vias; o que não mescla vira cópia "(conflito de …)"
- [x] `.jsonl` une as linhas
- [x] Apagar mais da metade do vault é recusado
- [x] Caminho que escapa do vault, ou que entra no estado da máquina, é recusado
- [x] Escrita sobre arquivo que mudou no meio é adiada, não sobrescrita
- [x] Descoberta por broadcast UDP; o endereço do par se atualiza sozinho
- [x] CLI `sync eu|servir|parear|pares|agora|descobrir|esquecer`
- [x] O segredo dos pares não entra no git do vault

## Validação

- `cargo test --workspace`
- `cargo check -p anotadinho-cli -p anotadinho-sync --target x86_64-pc-windows-gnu`
- CLI de verdade com dois vaults (servir, parear, descobrir, agora)

## Não-objetivos

- Janela e TUI (ciclos seguintes)
- Sincronização automática contínua
- Atravessar NAT/internet
