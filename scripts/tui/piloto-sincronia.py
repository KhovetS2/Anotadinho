#!/usr/bin/env python3
"""A sincronização da TUI num terminal de verdade (ciclo 547).

    python3 scripts/tui/piloto-sincronia.py

Dois vaults temporários: "mesa" atende pelo CLI (`sync servir --parear`) e
"note" é a TUI num tmux, pareada pelo CLI. Confere:

1. "Sincronizar: agora" não congela a tela. Um par a mais, num endereço
   que não responde, segura a sincronização ~5 s; nesse meio tempo a barra
   de comandos abre na hora, e o resumo chega depois, sozinho.
2. O automático: ligado pela barra, um arquivo novo na mesa chega à TUI
   sem tecla nenhuma (~45 s, só com quem anunciou na rede).

Espera CONDIÇÃO (texto na tela, arquivo no disco), nunca relógio.
"""

import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, AQUI)
from tela import esperar_tela, estavel, tmux  # noqa: E402

RAIZ = os.path.dirname(os.path.dirname(AQUI))
CLI = os.path.join(RAIZ, "target/debug/anotadinho-cli")
TUI = os.path.join(RAIZ, "target/debug/anotadinho-tui")


def porta_livre():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def main():
    for b in (CLI, TUI):
        if not os.path.exists(b):
            raise SystemExit(f"falta {b}: cargo build -p anotadinho-tui -p anotadinho-cli")
    tmp = tempfile.mkdtemp(prefix="anotadinho-sync-")
    mesa, note, cfg = (os.path.join(tmp, x) for x in ("mesa", "note", "cfg"))
    os.makedirs(cfg)
    s = f"sync-{os.getpid()}"
    servir = None

    def cli(vault, *args):
        return subprocess.run([CLI, "--vault", vault, *args], check=True, capture_output=True, text=True).stdout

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

    def esperar_arquivo(caminho, limite):
        ate = time.time() + limite
        while time.time() < ate:
            if os.path.exists(caminho):
                return True
            time.sleep(0.5)
        return False

    try:
        for v, nome in ((mesa, "mesa"), (note, "note")):
            cli(v, "init")
            cli(v, "sync", "eu", "--nome", nome)
        porta = porta_livre()
        log = open(os.path.join(tmp, "servir.log"), "w+")
        servir = subprocess.Popen([CLI, "--vault", mesa, "sync", "servir", "--porta", str(porta), "--parear"],
                                  stdout=log, stderr=subprocess.STDOUT)
        codigo = None
        for _ in range(50):
            log.seek(0)
            m = re.search(r"[A-Z0-9]{5}-[A-Z0-9]{5}", log.read())
            if m:
                codigo = m.group(0)
                break
            time.sleep(0.1)
        conferir(codigo is not None, "a mesa abriu um convite")
        cli(note, "sync", "parear", f"127.0.0.1:{porta}", codigo)
        # O par que não responde: 10.255.255.1 não roteia, e a conexão
        # espera o tempo inteiro (5 s) antes de desistir.
        pares = os.path.join(note, ".anotadinho/sync/pares.json")
        lista = json.load(open(pares))
        lista.append({"id": "0" * 24, "nome": "sumida", "segredo": "AAAA", "endereco": "10.255.255.1:47391"})
        json.dump(lista, open(pares, "w"))
        with open(os.path.join(mesa, "pages/da-mesa.md"), "w") as f:
            f.write("---\ntitle: Da mesa\n---\nveio da mesa\n")

        tmux("new-session", "-d", "-s", s, "-x", "150", "-y", "36",
             f"env XDG_CONFIG_HOME={cfg} TERM=xterm-256color {TUI} --vault {note}")
        esperar_tela(s, "páginas")

        # 1. Agora, sem congelar.
        comando("Sincronizar: agora")
        esperar_tela(s, "sincronizando", limite=2)
        # Congelada, a tela não muda até a sincronização acabar (5 s pelo
        # par sumido): a barra abrir em menos de 1,5 s, antes do resumo, é
        # a prova de que a rede saiu da thread da tela.
        antes = tmux("capture-pane", "-p", "-t", s)
        inicio = time.time()
        tmux("send-keys", "-t", s, ":")
        mudou = False
        while time.time() - inicio < 1.5:
            agora = tmux("capture-pane", "-p", "-t", s)
            if agora != antes and "recebido" not in agora:
                mudou = True
                break
            time.sleep(0.05)
        conferir(mudou, f"a barra abriu enquanto a sincronização roda ({time.time() - inicio:.2f} s)")
        tmux("send-keys", "-t", s, "Escape")
        tela = esperar_tela(s, "mesa: 1 recebido", limite=15)
        conferir("sumida:" in tela, "o par que não responde aparece com o erro, junto do resumo")
        conferir(os.path.exists(os.path.join(note, "pages/da-mesa.md")), "o arquivo da mesa chegou")

        # 2. Automático.
        comando("Sincronizar: automático")
        esperar_tela(s, "automática ligada", limite=3)
        with open(os.path.join(mesa, "pages/auto.md"), "w") as f:
            f.write("---\ntitle: Auto\n---\nsozinho\n")
        conferir(esperar_arquivo(os.path.join(note, "pages/auto.md"), 75), "o automático trouxe o arquivo novo sem tecla")
        esperar_tela(s, "mesa: 1 recebido", limite=5)
        print("✓ o resumo do automático apareceu na tela")
    finally:
        tmux("kill-session", "-t", s, check=False)
        if servir:
            servir.kill()
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
