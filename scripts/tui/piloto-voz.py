#!/usr/bin/env python3
"""O ditado da TUI num terminal de verdade (ciclo 550).

    python3 scripts/tui/piloto-voz.py

O pty não tem microfone: a TUI sobe com `ANOTADINHO_VOZ_WAV` (um seno de
1 s gerado aqui), e a configuração da voz (XDG temporário) aponta pra um
whisper-cli de mentira que imprime " Criar uma tarefa". Confere:

1. Numa página: "Voz: ditar" duas vezes, e o texto vira um bloco novo da
   página — no disco, depois do Ctrl+S (a TUI não grava sozinha).
2. Na conversa do projeto semeado pelo `init`: o texto vai pro campo de
   rascunho, somado ao que já estava digitado, sem mandar.

Espera CONDIÇÃO (texto na tela, arquivo no disco), nunca relógio.
"""

import json
import math
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import wave

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, AQUI)
from tela import esperar_tela, estavel, tmux  # noqa: E402

RAIZ = os.path.dirname(os.path.dirname(AQUI))
CLI = os.path.join(RAIZ, "target/debug/anotadinho-cli")
TUI = os.path.join(RAIZ, "target/debug/anotadinho-tui")
CONVERSA = "pages/projetos/meu-primeiro-projeto/conversas/geral.md"


def seno(caminho):
    with wave.open(caminho, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(16000)
        w.writeframes(b"".join(struct.pack("<h", int(math.sin(i * 0.05) * 12000)) for i in range(16000)))


def titulo(caminho):
    m = re.search(r"^title:\s*\"?(.+?)\"?\s*$", open(caminho).read(), re.M)
    return m.group(1)


def main():
    for b in (CLI, TUI):
        if not os.path.exists(b):
            raise SystemExit(f"falta {b}: cargo build -p anotadinho-tui -p anotadinho-cli")
    tmp = tempfile.mkdtemp(prefix="anotadinho-voz-")
    vault, cfg, dados = (os.path.join(tmp, x) for x in ("vault", "cfg", "dados"))
    s = f"voz-{os.getpid()}"

    def conferir(ok, o_que):
        print(("✓ " if ok else "✗ ") + o_que)
        if not ok:
            print(tmux("capture-pane", "-p", "-t", s, check=False))
            raise SystemExit(1)

    def comando(texto):
        tmux("send-keys", "-t", s, ":")
        esperar_tela(s, ":")
        tmux("send-keys", "-t", s, "-l", texto)
        estavel(s)
        tmux("send-keys", "-t", s, "Enter")

    def esperar_no_disco(caminho, trecho, limite=10):
        ate = time.time() + limite
        while time.time() < ate:
            if trecho in open(caminho).read():
                return True
            time.sleep(0.2)
        return False

    try:
        subprocess.run([CLI, "--vault", vault, "init"], check=True, capture_output=True)
        os.makedirs(os.path.join(cfg, "anotadinho"))
        whisper = os.path.join(tmp, "whisper-cli")
        with open(whisper, "w") as f:
            f.write("#!/bin/sh\nprintf ' Criar uma tarefa\\n'\n")
        os.chmod(whisper, 0o755)
        modelo = os.path.join(tmp, "ggml-falso.bin")
        open(modelo, "w").write("m")
        json.dump({"executavel": whisper, "modelo": modelo, "idioma": "pt"}, open(os.path.join(cfg, "anotadinho", "voz.json"), "w"))
        wav = os.path.join(tmp, "fala.wav")
        seno(wav)
        pagina = os.path.join(vault, "pages", "ditado.md")
        with open(pagina, "w") as f:
            f.write("---\ntitle: Ditado\n---\nprimeiro parágrafo\n")

        env = f"XDG_CONFIG_HOME={cfg} XDG_DATA_HOME={dados} ANOTADINHO_VOZ_WAV={wav} TERM=xterm-256color"
        tmux("new-session", "-d", "-s", s, "-x", "150", "-y", "36", f"env {env} {TUI} --vault {vault}")
        esperar_tela(s, "páginas")

        comando("Voz: estado")
        esperar_tela(s, "pronto pra ditar", limite=3)
        print("✓ Voz: estado diz que está pronto")

        # 1. Na página.
        comando("Ditado")
        esperar_tela(s, "primeiro parágrafo")
        comando("Voz: ditar")
        esperar_tela(s, "gravando", limite=3)
        comando("Voz: ditar")
        esperar_tela(s, "ditado: Criar uma tarefa", limite=10)
        # Sem gravação automática (ciclo 375), o ditado é uma edição como
        # outra: fica pendente até o Ctrl+S.
        tmux("send-keys", "-t", s, "C-s")
        conferir(esperar_no_disco(pagina, "Criar uma tarefa"), "o ditado virou bloco da página, no disco (Ctrl+S)")
        texto = open(pagina).read()
        conferir("primeiro parágrafo\n" in texto and texto.index("primeiro") < texto.index("Criar"), "depois do bloco do cursor, sem apagar nada")

        # 2. Na conversa do projeto.
        comando(titulo(os.path.join(vault, CONVERSA)))
        estavel(s)
        tmux("send-keys", "-t", s, "i")
        estavel(s)
        tmux("send-keys", "-t", s, "-l", "já escrito")
        estavel(s)
        tmux("send-keys", "-t", s, "Escape")
        estavel(s)
        antes = open(os.path.join(vault, CONVERSA)).read()
        comando("Voz: ditar")
        esperar_tela(s, "gravando", limite=3)
        comando("Voz: ditar")
        tela = esperar_tela(s, "ditado no campo da conversa", limite=10)
        conferir("já escrito Criar uma tarefa" in tela, "o ditado somou ao rascunho, no campo")
        conferir(open(os.path.join(vault, CONVERSA)).read() == antes, "e não mandou nada sozinho")
    finally:
        tmux("kill-session", "-t", s, check=False)
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
