# Ciclo 547 — sincronização da TUI em fundo e automática

Status: done

## Objetivo

Fechar o que o 542 deixou de fora: a TUI parava enquanto sincronizava ou
pareava, e não tinha a sincronização automática da janela.

## Critérios de aceite

- [x] "Sincronizar: agora" e "parear…" rodam numa thread; o resumo chega sozinho na barra de avisos
- [x] Uma operação de rede por vez, com aviso se já houver outra
- [x] "Sincronizar: automático com quem estiver na rede (liga/desliga)", mesma config da janela; ligar o automático liga o atendimento
- [x] A volta do automático a cada ~45 s, só com os pares que anunciaram há pouco
- [x] O que a sincronização trouxe é relido pelo mesmo caminho da mudança vinda de fora (respeita o que está digitado)

## Validação

- `cargo test -p anotadinho-tui` (foto da paleta filtrada regravada: o comando novo entra na lista)
- `python3 scripts/tui/piloto-sincronia.py` — TUI num tmux
- `cargo check -p anotadinho-tui --target x86_64-pc-windows-gnu`

## Não-objetivos

- Tela própria de sincronização na TUI (continua pela barra de comandos)
