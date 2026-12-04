@echo off
rem Porta do agente de MENTIRA no Windows (par do agente-falso.sh).
rem
rem O Windows não executa shebang, então o `.sh` não roda por aqui
rem (os error 193). O `.cmd` é o que o CreateProcess aceita, e a lógica
rem fica no `.ps1` — cmd puro não escapa JSON nem lê o stdin inteiro.
rem
rem Atenção: a biblioteca padrão do Rust RECUSA argumento com quebra de
rem linha pra `.cmd`. Prompt de várias linhas tem que ir pelo stdin
rem (EntradaPrompt::Stdin); o `.ps1` lê de lá quando falta o argumento.
powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%~dp0agente-falso.ps1" %*
exit /b %ERRORLEVEL%
