---
id: "533"
titulo: "Redesign, casca: lateral de altura total com marca e atalhos; abas e controles na mesma barra"
status: done
criado: 2026-11-30
autor: agente
prioridade: alta
depende_de: ["530"]
estima_min: 150
---

# 533 — casca

Origem: `anotadinho-redesign-canvas.pdf`. Atalhos aprovados pela pessoa em
2026-11-29.

## Critérios de aceite

- [x] A lateral vai do topo ao rodapé: marca, atalhos e a árvore.
- [x] Início abre a página inicial (ou `pages/incio.md`); Editor, Kanban,
      Calendário, Grafo, Conversa e Projeto abrem a última daquele tipo,
      senão a criada mais recentemente, senão oferecem criar.
- [x] Propostas (com contagem), Painel do agente, Tags, Assets e
      Configurações (o menu da engrenagem).
- [x] O atalho da página aberta fica aceso.
- [x] Recolhida, a lateral mostra os atalhos como ícones.
- [x] Abas, propostas, tema, engrenagem e botões da janela numa barra só;
      o vazio dela arrasta a janela.
- [x] Sem vault aberto, os botões da janela continuam lá.

## Comandos de validação

```bash
cd ui && cargo test && trunk build
node scripts/uitest/run.mjs
```

## Não-objetivos

- Rodapé da lateral (estado do agente e ramo do git): ciclo próprio, pede
  dado que a janela ainda não tem. O indicador do git fica na barra.
- Busca acima dos atalhos: ela continua junto da árvore que filtra.
