---
id: "531"
titulo: "GPUI: fatia sólida do editor pra um comparativo que se sustente"
status: done
criado: 2026-11-23
autor: agente
prioridade: media
depende_de: ["530"]
---

# 531 — o comparativo do 530 era frágil

O 530 comparava uma lista de linhas de 24px sem quebra contra o editor
inteiro. Este ciclo põe no GPUI o caminho real: lista de altura variável,
tipos de bloco, marcas inline, edição, seleção por blocos e salvar, sobre o
mesmo `core`/`vault`, e refaz os cenários do `--estresse`.

## Critérios de aceite

- [x] Modelo de edição sem GPUI, com testes (5).
- [x] Vista com `list` de altura variável + `inline::trechos`.
- [x] Seis cenários espelhando o estresse, cada um conferindo o EFEITO.
- [x] `--sabotar` faz os cenários de tecla reprovarem.
- [x] README com tabela do que existe e do que não existe, e quais números são comparáveis.
- [ ] Equivalência do web nos cenários sem par (seleção, salvar, abrir) — fora de escopo.
