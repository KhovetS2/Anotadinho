# Agente de MENTIRA pro Windows — par do agente-falso.sh.
#
# Cobre só os modos que os testes de `cargo test` usam: --responder
# (padrão), --args, --mudo, --falhar, --stream, --aider e --propor. Os
# outros (--devagar, --codex, --tarefa-saas, ...) seguem só no .sh, que é
# o que a suíte de UI e o piloto da TUI rodam.
#
# O prompt é o segundo argumento; faltando, vem do stdin (é o único jeito
# de um prompt de várias linhas chegar a um `.cmd`).
$ErrorActionPreference = 'Stop'

# Sem isto o PowerShell 5.1 fala em página de código OEM e `não`/`concluída`
# chegam como lixo.
$utf8 = New-Object System.Text.UTF8Encoding $false
[Console]::OutputEncoding = $utf8
[Console]::InputEncoding = $utf8
$OutputEncoding = $utf8

function Escrever([string]$texto) { [Console]::Out.Write($texto) }

# Guarda a linha inteira antes de consumir os pares extras: é ela que o
# modo --args devolve.
$todos = $args -join ' '

# Pastas, sessão e config MCP chegam ANTES do modo (ciclos 216, 426, 433,
# 529). Sem consumi-los o `switch` caía no ramo genérico.
$i = 0
$retomada = ''
while ($i -lt $args.Count) {
    $a = [string]$args[$i]
    if ($a -eq '--add-dir' -or $a -eq '--mcp-config') { $i += 2; continue }
    if ($a -eq '--resume') { $retomada = [string]$args[$i + 1]; $i += 2; continue }
    if ($a -like '--allowedTools=*') { $i += 1; continue }
    break
}
$modo = if ($i -lt $args.Count) { [string]$args[$i] } else { '' }
$prompt = ''
if (($i + 1) -lt $args.Count) {
    $prompt = [string]$args[$i + 1]
} elseif ([Console]::IsInputRedirected) {
    $prompt = [Console]::In.ReadToEnd()
}

# O prompt entra em JSON, então precisa ser ESCAPADO (achado no ciclo 422).
function Escapar([string]$s) {
    return ($s.Replace('\', '\\').Replace('"', '\"') -replace "[\r\n\t]", ' ')
}

switch ($modo) {
    '--args' { Escrever("$todos`n"); exit 0 }
    '--mudo' { exit 0 }
    '--falhar' { [Console]::Error.WriteLine('erro proposital'); exit 3 }

    '--aider' {
        Escrever("Applied edit to soma.js`n`nRESULTADO: conclu$([char]0xED)da`n`nTokens: 813 sent, 65 received.`nCommit ad13deb refactor(soma.js)`n")
        exit 0
    }

    '--stream' {
        $sessao = if ($retomada) { $retomada } else { 'sessao-falsa-1' }
        Escrever("{`"type`":`"system`",`"subtype`":`"init`",`"session_id`":`"$sessao`"}`n")
        Escrever("{`"type`":`"assistant`",`"message`":{`"content`":[{`"type`":`"tool_use`",`"name`":`"Read`"}]}}`n")
        Start-Sleep -Seconds 1
        Escrever("{`"type`":`"assistant`",`"message`":{`"content`":[{`"type`":`"text`",`"text`":`"pensando alto`"}]}}`n")
        Start-Sleep -Seconds 1
        $escapado = Escapar $prompt
        Escrever("{`"type`":`"result`",`"is_error`":false,`"result`":`"RESPOSTA para: $escapado`",`"usage`":{`"input_tokens`":12000,`"output_tokens`":800},`"total_cost_usd`":0.0432}`n")
        exit 0
    }

    # PROPÕE de verdade, pela mesma porta de um agente real (ciclo 413).
    '--propor' {
        # Fecha no ". Para agir": o diretório temporário pode ter ponto no
        # nome. Greedy de propósito, igual ao sed do .sh.
        $vault = ''; $alvo = ''
        if ($prompt -match 'O vault est[^\r\n]* em ([^\r\n]*)\. Para agir') { $vault = $Matches[1] }
        if ($prompt -match 'PROPONHA (\S+)') { $alvo = $Matches[1] }
        if (-not $vault -or -not $alvo) {
            [Console]::Error.WriteLine('n' + [char]0xE3 + 'o achei vault ou alvo no prompt')
            exit 4
        }
        $cli = if ($env:ANOTADINHO_CLI) { $env:ANOTADINHO_CLI } else { 'anotadinho-cli' }
        # Por arquivo, e não por pipe: o PowerShell 5.1 acrescenta CRLF ao
        # que entra num executável nativo, e isso mudaria o conteúdo
        # proposto em relação ao do .sh.
        $conteudo = "---`ntitle: Proposta do falso`n---`n`nAtalho pra duplicar um cart$([char]0xE3)o do kanban.`n"
        $tmp = [System.IO.Path]::GetTempFileName()
        try {
            [System.IO.File]::WriteAllText($tmp, $conteudo, $utf8)
            & $cli --vault $vault propor $alvo --file $tmp --motivo ('avalia' + [char]0xE7 + [char]0xE3 + 'o') --autor 'falso'
            $codigo = $LASTEXITCODE
        } finally {
            Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
        }
        if ($codigo -ne 0) { [Console]::Error.WriteLine('propor recusado'); exit 5 }
        Escrever("propus $alvo no vault $vault`n")
        exit 0
    }
}
Escrever("RESPOSTA para: $prompt")
