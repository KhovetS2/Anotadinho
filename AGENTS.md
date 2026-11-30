# AGENTS.md — Anotadinho

Você está trabalhando no Anotadinho: um editor de notas markdown que
também é o painel do próprio desenvolvimento. As notas moram em
`VaultAnotadinho/`, DENTRO deste repositório.

Leia isto inteiro antes de mexer em qualquer coisa.

## Os primeiros noventa segundos

Nesta ordem, sempre:

```bash
cargo build -p anotadinho-cli                        # se ainda não existir
./target/debug/anotadinho-cli --vault VaultAnotadinho contexto
```

`contexto` devolve, numa chamada: onde as coisas moram, o que está em cada
etapa do fluxo, o que espera revisão, quais padrões existem pra anexar e
quais prompts padrão estão disponíveis. É a foto que antes custava uma
dezena de `list-pages` e `read` — e que, sem ela, quase sempre não era
tirada, e o trabalho começava no escuro.

Depois:

1. Leia a **spec ou proposta** que originou o pedido, inteira.
2. Leia os **padrões do assunto** (`pages/padroes/`). Eles são cicatrizes
   de bugs reais: cada um evita um erro que já custou um ciclo.
3. Só então mexa em código.

## O que este projeto é

| Camada | Tecnologia |
|---|---|
| Runtime | Tauri 2.x |
| Backend | Rust puro (workspace em `crates/`) |
| UI | Yew 0.21 + WASM, servido por `trunk` |
| Editor | um `contenteditable` por bloco |
| CSS | BEM, tokens em `:root`, claro e escuro |
| Testes | `cargo test --workspace` + harness de DOM |

```
crates/core/   modelos, markdown, embeds, query, fluxo, agente
crates/vault/  I/O e watcher
crates/ipc/    handlers dos comandos Tauri
crates/cli/    anotadinho-cli (seu canal com o vault)
ui/src/        frontend Yew: components/, api.rs, state.rs, styles/
src-tauri/     entry point e comandos
cycles/        tasks e status, um por ciclo
scripts/uitest/ harness de UI
docs/          arquitetura e design system
```

## Fale com o vault pelo `anotadinho-cli`, não pelo `cat`

O vault é markdown, então dá pra ler com `cat` e escrever com `>`. **Não
faça isso.** O frontmatter é YAML e os embeds inline
(`{{ type: "..." }} … {{ /X }}`) têm formato próprio; montar isso na mão
corrompe página, e já corrompeu (ciclo 064).

```bash
alias cli='./target/debug/anotadinho-cli --vault VaultAnotadinho'

cli list-pages --tag spec --status aprovada   # o que existe
cli read pages/specs/x.md                     # conteúdo bruto
cli read 'pages/specs/x.md^bloco'             # UM bloco só
cli search "termo"                            # full-text
cli query --from pages/specs                  # o mesmo motor do embed
cli embed list pages/x.md                     # embeds da página
cli embed get pages/x.md 0                    # YAML de um embed
cli set-property pages/x.md status aprovada   # frontmatter, corpo intocado
cli embed check pages/x.md                    # valida embeds antes de gravar
cli contexto                                  # o mapa do vault (comece por aqui)
cli init                                      # semeia um vault novo
```

Se o binário não existir: `cargo build -p anotadinho-cli`.

### Escrever no vault: proponha, não grave

```bash
cli propor pages/specs/nova.md --file /tmp/conteudo.md --motivo "por quê"
cli propostas          # o humano revisa
```

O arquivo de `--file` pode estar fora do vault; quem precisa estar dentro
é a página alvo. Página nova e página existente usam o mesmo comando.

Em página que já existe, prefira mandar só o que muda (ciclo 537):

```bash
cli propor pages/specs/x.md --trechos /tmp/trocas.yaml --motivo "por quê"
# - antigo: "linha copiada exata da página"
#   novo: "o que entra no lugar"
# - novo: "sem `antigo`, acrescenta no fim"
```

Pedidos pra mesma página se somam numa proposta só. Quando dois mudam o
mesmo trecho, o segundo é recusado; `--refazer` com a página inteira
substitui a proposta pendente.

Duas tarefas com o mesmo número, ou fora de ordem? Não renomeie arquivo:
`cli tarefa renumerar <pagina> [--para N]` propõe a troca, e aplicar leva
a conversa, o `depende:` e os links junto (ciclo 538).

`propor` grava um diff pra revisão humana em vez de escrever direto. É o
modo recomendado pra você. Uma nota é trabalho de alguém: sobrescrever
sem revisão não é um risco teórico, é o que já aconteceu.

### Fechar o que você fez

Ao terminar uma execução, registre — propondo, como tudo mais:

```bash
cli etapa pages/propostas/x.md --para concluida --resumo -   # resumo pelo stdin
cli etapa pages/propostas/x.md --para bloqueada --resumo -   # quando não deu
```

Isso muda a etapa no embed e o `status` no frontmatter, juntos, e entra na
fila de revisão. **Não avance etapa de outro jeito**, e não diga que
terminou quando não terminou: `bloqueada` com o motivo no resumo vale
mais que `concluida` mentindo.

**Nunca esvazie uma página.** Gravar vazio por cima de página com
conteúdo é recusado pelo app, e é sinal de bug — se você chegou nisso,
pare e explique.

## O ciclo de trabalho

Uma feature = UM ciclo. A ordem importa:

1. `cycles/tasks/{id}-{slug}.md` com objetivo, critérios de aceite,
   comandos de validação e não-objetivos
2. Implementar
3. **Validar** (seção abaixo) — não pule
4. Marcar a task `done` e os checkboxes `[x]`
5. `cycles/status/{id}-{timestamp}-done.md` com o que foi feito e como
   foi verificado
6. Commit `feat({id}): …` ou `fix({id}): …`

Não pergunte se deve seguir pro próximo ciclo. Siga.

O número do ciclo é o maior em `cycles/tasks/` mais um.

## Validação

```bash
cargo test --workspace
cd ui && trunk build
cargo build --manifest-path src-tauri/Cargo.toml
```

Mexeu em algo que fala com o sistema — processo, caminho, arquivo? Some
o alvo do Windows também. Não é empacotamento: é checagem de tipos, e
compila os ramos `#[cfg(windows)]` que o build do Linux nem lê.

```bash
rustup target add x86_64-pc-windows-gnu   # uma vez
cargo check --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu
cargo check -p anotadinho-tui -p anotadinho-cli --target x86_64-pc-windows-gnu
```

Se der `can't find crate for core` com o alvo instalado, o `cargo` que
está rodando não é o do rustup: o Rust empacotado pela distribuição
(`/usr/bin/cargo` no Fedora) vem antes no `PATH` e não enxerga os alvos
do rustup. Ponha `~/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin`
na frente. O erro tem cara de "o projeto não compila pro Windows", e não
é isso (ciclo 448).

E a regra que vem junto: quando o comportamento depende do sistema, o
sistema entra por **parâmetro**, não por `cfg!` no meio da lógica. Um
`cfg!` embutido faz o teste medir a máquina de quem roda, e aí o caminho
do Windows nunca é exercido. `agente::resolver_executavel` e
`vault::caminho::recortar` são os dois modelos.

Mexeu em UI? O harness também. Ele roda contra o app DE VERDADE, porque
bug de DOM não aparece em `cargo test`:

```bash
node scripts/uitest/run.mjs      # sai != 0 se quebrou
node scripts/uitest/run.mjs foo  # só cenários que casam com "foo"
```

Mexeu em algo que roda sobre o vault inteiro, ou no caminho de render de
um embed? As duas baterias de ESCALA respondem a outra pergunta —
"continua respondendo quando o conteúdo cresce?" — e ficam fora das
suítes normais porque medem tempo:

```bash
cargo test -p anotadinho-ipc --test estresse -- --ignored --nocapture
node scripts/uitest/run.mjs --estresse
```

Os tetos delas não são metas de desempenho: são alarmes de mudança de
ORDEM. E a regra que veio junto (ciclo 259): **um teto que nunca foi
visto reprovando não vale nada.** Ao escrever um, quebre de propósito o
que ele deveria pegar e confirme que ele reprova. O primeiro limite de
linearidade que escrevi deixou passar a regressão que eu já sabia estar
lá; e dois cenários de UI mediam zero elemento em zero milissegundo e
passavam com folga, porque conferiam o TEMPO sem conferir o EFEITO.

**Fixture de YAML em literal Rust não leva `\` de continuação.** A
indentação da linha seguinte vaza pra dentro do YAML (`- Backlog` vira
`- Backlog             items:`), o parser cai no default e o teste mede
outra coisa — passando ou reprovando por motivo errado. Aconteceu três
vezes em ciclos diferentes no mesmo dia (283, 284, 296). Escreva o
literal numa linha só, ou em `concat!`.

**A TUI se roda num pty, não na mão.** `crates/tui` não aparece na suíte
de UI — ela fala com a janela Tauri. O que pega defeito ali é rodar o
binário num pseudoterminal (`pty.fork` + `TIOCSWINSZ` pra a janela não
nascer 0×0) e dirigir teclas por script. Foi assim que apareceu o fence
do embed vazando pro desenho no ciclo 286 — um defeito que os testes de
unidade não veriam, porque cada um deles olhava uma peça certa.

**`trunk serve` não observa `crates/`.** Ele reconstrói quando um fonte
de `ui/` muda; mudança só no núcleo NÃO chega ao app, e a suíte julga o
binário velho sem avisar. Os ciclos que mexem nos dois lados escondem
isso — o rebuild vem pelo lado da UI. Quando a mudança for só do núcleo,
force o rebuild tocando um fonte de `ui/` com mudança de CONTEÚDO
(`touch` não basta: ele compara conteúdo) e confira que `ui/dist/*.wasm`
ficou mais novo que o fonte antes de medir qualquer coisa.

**Mexeu no editor? Rode `--estresse`.** Ela fica fora de `todos` por
bons motivos — leva minutos e mede tempo — e o preço disso é que ela
apodrece calada. No ciclo 282 ela estava 1 de 9: um ciclo tinha tornado
duas asserções impossíveis (a lista virou grupo `contenteditable=
"false"`, e a asserção contava lista junto com parágrafo) e outro tinha
posto um `O(n×m)` no caminho do `oninput` — 1,44 milhão de comparações
por caractere digitado numa página de 1200 blocos. Nenhum dos dois
apareceu na suíte principal, cujas páginas têm três parágrafos.

**Espere o elemento que você vai TOCAR, não um parente dele.** Esperar
por um sinal PRÓXIMO — a aba entrou na barra, o embed renderizou — e
agir no mesmo instante sobre outro elemento é corrida, e ela reprova com
cara de defeito do app (`null is not an object`). Três cenários
reprovaram assim no ciclo 276, inclusive isolados, o que me fez suspeitar
de regressão minha por um bom tempo. O que separou foi refazer os passos
na mão: passaram todos, e a única diferença era uma pausa que eu tinha
posto sem pensar. Condição, nunca relógio — e `PAUSA` que faz um cenário
passar é sintoma, não conserto.

E vale nas DUAS formas — a encadeada e a que separa em duas instruções:

```js
document.querySelector('.x').click();              // pega fácil
const alvo = document.querySelector('.x');
alvo.focus();                                      // a mesma corrida
```

A segunda escapou da varredura do ciclo 277 e voltou a morder no 289,
com a mesma assinatura (`null is not an object`).

**Não tente subir o app você mesmo.** `./scripts/dev.sh` abre uma janela
e fica rodando pra sempre; num comando não-interativo isso trava, e num
sandbox costuma nem começar. Quem deixa o app de pé é a pessoa, num
terminal dela.

O harness fala com o app por WebSocket em `127.0.0.1:9223`. Se ele
responder

```
✗ não consegui falar com o app na porta 9223.
```

o app não está aberto: **peça pra pessoa abrir** e diga que a validação
de UI ficou pendente. Não marque o ciclo como validado, não escreva o
status `done` e não commite. Um ciclo de UI sem harness é meio ciclo, e
dizer o contrário é pior do que não ter rodado.

Se a falha for `Operation not permitted (os error 1)` ao abrir socket, é
o sandbox sem rede: relate exatamente isso, porque é configuração do
agente e não do repositório.

O app instalado usa a porta 9323, então ele e o dev convivem — mas
**nunca deixe dois apps abertos no mesmo vault**: os dois escrevem nos
mesmos arquivos.

### Gesto que vem de fora do app

Arrastar arquivo do gerenciador, colar do sistema, diálogo nativo, atalho
global: **cenário sintético não prova a fronteira**, só o caminho depois
dela. Quem monta o evento é o teste, e ele monta o formato que quem
escreveu imaginou — o sistema operacional não consultou ninguém.

Meça antes de consertar: sonda na janela de verdade, gesto de verdade,
payload gravado INTEIRO. Escreva o cenário reproduzindo o que mediu. E
confirme à mão — verde no harness não conclui um ciclo que mexe na
fronteira.

Custou três ciclos aprendendo isso com o arrasto de imagem. O padrão está
em `pages/padroes/fronteira-do-sistema.md`; anexe-o quando o assunto
encostar aí.

### Snapshot visual

`node scripts/uitest/run.mjs` confere o estilo computado dos embeds
contra `scripts/uitest/baseline/`. Mudou estilo de propósito?

```bash
node scripts/uitest/snapshot.mjs --atualizar query
```

Só regrave a baseline depois de OLHAR a tela e confirmar que ficou certo.
Regravar pra calar o teste desfaz o motivo dele existir (ciclo 187).

## Regras que não se negociam

- **Nada de `execCommand`** pra inserir no editor. Use
  `insert_embed_marker_at_cursor` / `insert_element_at_cursor`.
- **Serialize YAML com `serde_yaml`**, nunca montando string.
- **CSS só com tokens** de `ui/src/styles/main.css`, classes em BEM,
  `color-mix` pra translúcidos. Nada de hex ou px cru.
- **Ícone novo entra em `ui/src/components/icon.rs`**. Nada de emoji.
- **Marque `data-nav-item` / `data-nav-group`** no DOM novo, senão ele
  nasce inalcançável por teclado.
- **`use_state` capturado em closure fica CONGELADO.** Se o valor muda
  entre a criação do closure e a execução dele, use `use_mut_ref`. Esse
  bug já voltou nos ciclos 155, 157, 201 e 213 — se você está lendo
  estado de dentro de um efeito ou timer, é quase certo que é ele.
- **Comentário explica POR QUÊ**, não o quê. Registre o bug que a linha
  evita, não a sintaxe.
- Escreva em português, como o resto do repositório.

## Fluxo de spec e proposta

O vault guarda o trabalho em três artefatos, e a diferença entre eles é
o que mantém o processo honesto:

- **Spec** (`pages/specs/`) — requisitos funcionais e não funcionais,
  critérios de aceite, fora de escopo. **O QUE** precisa existir. Nunca
  diz como implementar.
- **Proposta** (`pages/propostas/`) — abordagem, etapas, alternativas
  descartadas, riscos. **COMO** atender aquela spec. Recusar uma
  proposta não recusa a spec.
- **Execução** — o trabalho, a partir de uma proposta aprovada.

Cada um tem um embed `{{ type: "fluxo" }}` com a etapa. Só o humano
avança etapa.

**Se um requisito estiver ambíguo, aponte a ambiguidade — não decida por
conta.** E se a abordagem aprovada se mostrar inviável no meio da
execução, PARE e explique: mudar de abordagem exige proposta nova.

## Como responder

O que você escreve é lido por alguém que já conhece o projeto e vai
decidir alguma coisa com base naquilo. Então:

- **Diga o que mudou e como você validou.** Nessa ordem, no começo.
- **Não reconte o arquivo.** Quem pediu tem o diff; repetir o conteúdo em
  prosa não acrescenta e enterra o que importa.
- **Aponte o que ficou de fora**, e por quê. Silêncio sobre um pedaço não
  feito é a pior forma de entregar.
- **Uma descoberta inesperada vale mais que três parágrafos de resumo.**
  Se você encontrou a causa real de um bug, ou um acoplamento que ninguém
  veria quebrar, é isso que deve estar em destaque.
- **Não peça confirmação pra seguir.** Se o próximo passo é óbvio pelo
  ciclo, faça.
- Sem preâmbulo, sem "vou começar agora", sem repetir o pedido de volta.

Se você errou, corrija e siga. Não faça retrospectiva do erro.

## Quando você não conseguir

Relate o que faltou, com precisão, em vez de contornar:

- Sem permissão de escrita? Diga qual caminho e qual operação falhou.
- Sem acesso a um diretório? Diga qual. A pasta de trabalho é escolhida
  pela pessoa nas configurações do agente, e `--add-dir` acrescenta
  outras.
- Não deu pra validar? Diga o que não rodou e por quê.

Um relatório honesto do que faltou vale mais que um ciclo marcado como
pronto sem ter sido.

## Onde ler mais

- `docs/architecture.md` — como o código está organizado
- `docs/design-system.md` — tokens, BEM, componentes
- `VaultAnotadinho/pages/produto/como-usar-modo-agentico.md` — o fluxo
  visto pelo humano
- `cycles/tasks/` — 216 ciclos de histórico. Antes de mudar algo que
  parece estranho, procure o ciclo que o criou: quase todo detalhe
  esquisito é cicatriz de um bug real.
