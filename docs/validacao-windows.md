# Validação manual no Windows

Roteiro pra rodar **num Windows de verdade** (PowerShell, não WSL). Existe
porque a spec `Rodar no Windows` registra que nada foi executado lá: só
`cargo check --target x86_64-pc-windows-gnu` (tipos) e teste unitário da regra.
Isso cobre "compila" e "a regra está certa"; não cobre "roda".

Cada passo diz o que **colar de volta** no agente. Passo que não deu: cole a
saída e pare ali — não improvise o conserto.

Estado do que já foi checado de fora (2026-11-23, Linux/WSL):
`cargo check` do `src-tauri`, `anotadinho-tui` e `anotadinho-cli` para
`x86_64-pc-windows-gnu` passam; `cargo test --workspace` verde.

## 0. Preparo

Fora do WSL, num PowerShell, na pasta do repositório **clonada no disco do
Windows** (não em `\\wsl$\…`: o watcher e os caminhos se comportam diferente
em share de rede, e isso contaminaria a medida).

```powershell
rustc -vV | Select-String host        # esperado: x86_64-pc-windows-msvc (ou gnu)
cargo build -p anotadinho-cli
cargo test --workspace                # cole o resumo "test result" de cada crate
```

**Cole:** o `host:` e quantos testes falharam, com o nome de cada um.

## 1. Os agentes são achados (ciclos 255 e 528)

`claude` e `opencode` são shims `.cmd` do npm; `Command::new` não resolve
`.cmd`. É o item B1 da spec. No Windows o ciclo 528 diz "nada muda" no PATH.

```powershell
where.exe claude
where.exe opencode
.\target\debug\anotadinho-cli.exe --vault VaultAnotadinho contexto
```

Depois, **abra o app pelo menu Iniciar / atalho, não por um terminal** (é a
diferença que o 528 corrigiu no Linux: o app aberto pelo menu não herda o PATH
do terminal). Em Configurações do agente, escolha o preset do Claude e rode a
verificação.

**Cole:** a saída do `where.exe`; se a verificação do agente achou o binário; a
mensagem exata se não achou.

## 2. Ferramentas do Anotadinho no `-p` (ciclo 529)

O app liga o MCP com `--mcp-config` e libera `--allowedTools=mcp__anotadinho`.
Risco no Windows: aspas e `=` passando por `claude.cmd` → `cmd.exe`, e caminho
do config com `\`.

Numa conversa de um projeto, peça: *"use ler_pagina para ler
pages/produto/como-usar-modo-agentico.md e me diga o título"*, e depois *"use
propor para criar pages/teste-windows.md com uma linha"*.

**Esperado:** leu a página; e `anotadinho-cli propostas` mostra a proposta.
**Cole:** a resposta do agente; se aparecer "não foi autorizado", a linha de
comando completa que o app montou (aparece no registro da execução).

## 3. Cancelar alcança os netos (ciclo 255, item D1)

No Unix o app usa `setpgid`/`killpg`. No Windows o wrapper Node deixa
processos filhos; cancelar tem que matar a árvore.

Inicie uma execução longa (peça ao agente algo que leve minutos), clique em
cancelar, e confira:

```powershell
Get-Process node, claude, opencode -ErrorAction SilentlyContinue
```

**Esperado:** nenhum sobrando. **Cole:** a lista de processos que ficaram.

## 4. opencode (ciclo 527)

Prompt pelo stdin, leitura do stream JSON e registro de consumo.

Troque o agente da conversa para o preset do opencode e mande uma pergunta
curta. Depois `anotadinho-cli --vault <seu-vault> projeto numeros`.

**Esperado:** resposta no balão, tokens e custo registrados. **Cole:** a
resposta e a linha de números; se a resposta vier vazia, o stream bruto.

## 5. Caminhos e vault (ciclos 241, 255)

Abra o vault de exemplo (`VaultAnotadinho`) pelo app.

- A árvore da sidebar tem hierarquia (pastas dentro de pastas), não uma lista
  achatada — era o B4: `\` no lugar de `/` e tudo parava de casar em silêncio.
- Prompts padrão aparecem (`pages/prompts-default`).
- Clique num wikilink `[[...]]` e a página abre.
- Instale/abra com o vault num caminho **com espaço** (`C:\Meus Documentos\vault`).

**Cole:** o que não apareceu.

## 6. TUI (spec `TUI no Windows`, ainda em rascunho)

```powershell
cargo run -p anotadinho-tui -- --vault VaultAnotadinho
```

Windows Terminal e `cmd.exe` antigo se comportam diferente com teclas e cores.
Abra uma página, navegue, saia com `q`.

**Cole:** capturas ou a descrição do que quebrou (teclas mortas, cor errada,
tela em branco).

## 7. Suíte de UI no Windows (opcional)

O harness depende de `node` e do app de dev na porta 9223.

```powershell
# o dev.sh é bash e não há equivalente em PowerShell; suba o app de dev assim:
cd src-tauri; cargo tauri dev        # num terminal, deixe aberto
# em outro terminal, na raiz do repositório:
node scripts\uitest\run.mjs
```

Esperado: a mesma suíte do Linux. Falhas aqui que não existem no Linux são
exatamente o que este roteiro procura.

**Cole:** o resumo "N/M cenários passaram" e as falhas.

---

Depois de colar os resultados, o agente transforma cada falha em ciclo com
critério de aceite e atualiza a spec `Rodar no Windows` (que hoje diz "Nada
disto foi testado numa máquina Windows").
