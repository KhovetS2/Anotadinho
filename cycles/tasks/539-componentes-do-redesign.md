# Ciclo 539 — componentes do redesign

Status: done

## Objetivo

Botões, selos, campos, marcação, interruptor, tecla, cartões, avisos e abas
como na folha de componentes do redesign.

## Critérios de aceite

- [x] Botão principal em cor cheia; perigo em vermelho cheio
- [x] Botão sem variante deixa de sair no cinza do sistema
- [x] Selos com tons (destaque, neutro, ok, atenção, erro, informação)
- [x] Campos, `select`, marcação e interruptor no estilo novo
- [x] Texto sobre o destaque contrasta, inclusive com destaque escolhido
- [x] Aba ativa com ponto; aviso do projeto com borda

## Validação

- `cd ui && cargo test`
- Harness completo e snapshot de `kanban` e `table`

## Não-objetivos

- Linhas de diff e item de navegação (já estavam próximos)
- Botões dos embeds que não usam `.btn`
