---
id: "531"
titulo: "Abas: a aba inteira responde ao clique, o texto não é selecionado e o fechar tem área de verdade"
status: done
criado: 2026-11-29
autor: agente
prioridade: alta
depende_de: ["530"]
estima_min: 30
---

# 531 — clique nas abas

Relato da pessoa: ao ciclar entre páginas pelas abas, o clique às vezes
não troca a tela e seleciona o texto; o botão de fechar é ruim de clicar.

## Causa

- Só o `<span>` do título tinha `onclick`: a margem da aba não fazia nada.
- `user-select: none` sem o prefixo `-webkit-`, que o WebKitGTK exige.
- O `×` ocupava o tamanho do próprio caractere.

## Critérios de aceite

- [x] Clicar em qualquer ponto da aba abre a página dela.
- [x] Arrastar ou clicar duas vezes na barra não seleciona texto.
- [x] O botão de fechar tem pelo menos 20×20 px e não abre a aba.
- [x] Enter/Espaço no título continua abrindo a aba.

## Comandos de validação

```bash
cargo test --workspace
cd ui && trunk build
cargo build --manifest-path src-tauri/Cargo.toml
node scripts/uitest/run.mjs
```

## Não-objetivos

- Visual novo da barra de abas (532).
- Fechar com o botão do meio, reordenar abas.
