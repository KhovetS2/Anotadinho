//! Duas cópias do vault conversando por TCP de verdade (ciclo 540).

use std::path::{Path, PathBuf};

use anotadinho_sync::{parear, sincronizar, Estado, Servidor};

const QUANDO: &str = "2026-12-03 10:00";

struct Maquina {
    _dir: tempfile::TempDir,
    raiz: PathBuf,
}

impl Maquina {
    fn nova(nome: &str) -> Self {
        let dir = tempfile::TempDir::new().unwrap();
        let raiz = dir.path().to_path_buf();
        std::fs::create_dir_all(raiz.join("pages")).unwrap();
        Estado::do_vault(&raiz).renomear(nome).unwrap();
        Self { _dir: dir, raiz }
    }
    fn escrever(&self, c: &str, t: &str) {
        let p = self.raiz.join(c);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    }
    fn ler(&self, c: &str) -> Option<String> {
        std::fs::read_to_string(self.raiz.join(c)).ok()
    }
    fn arquivos(&self) -> Vec<String> {
        anotadinho_sync::disco::varrer(&self.raiz).unwrap().into_keys().collect()
    }
}

/// A atende, B pareia e sincroniza com A.
fn par() -> (Maquina, Maquina, Servidor, String) {
    let (a, b) = (Maquina::nova("mesa"), Maquina::nova("notebook"));
    let srv = Servidor::iniciar(a.raiz.clone(), 0).unwrap();
    let codigo = srv.convidar();
    let endereco = format!("127.0.0.1:{}", srv.porta);
    let p = parear(&b.raiz, &endereco, &codigo, 0).unwrap();
    assert_eq!(p.nome, "mesa");
    assert_eq!(Estado::do_vault(&a.raiz).pares()[0].nome, "notebook", "os dois lados guardaram o par");
    assert!(srv.convite().is_none(), "o convite é de uso único");
    (a, b, srv, p.id)
}

fn sync(b: &Maquina, par: &str) -> anotadinho_sync::Relatorio {
    sincronizar(&b.raiz, par, None, 0, QUANDO).unwrap()
}

#[test]
fn primeira_vez_junta_os_dois_lados_e_a_segunda_nao_faz_nada() {
    let (a, b, _srv, id) = par();
    a.escrever("pages/da-mesa.md", "mesa\n");
    a.escrever("assets/foto.png", "\u{89}PNG binário");
    b.escrever("pages/do-note.md", "note\n");
    let r = sync(&b, &id);
    assert_eq!(r.recebidos.len(), 2, "{r:?}");
    assert_eq!(r.enviados, ["pages/do-note.md"]);
    assert_eq!(a.arquivos(), b.arquivos());
    assert!(a.arquivos().iter().all(|c| !c.starts_with(".anotadinho/sync")), "o estado da máquina não viaja");
    assert!(sync(&b, &id).nada());
}

#[test]
fn edicoes_em_linhas_diferentes_mesclam_e_no_mesmo_lugar_viram_copia() {
    let (a, b, _srv, id) = par();
    a.escrever("pages/x.md", "um\ndois\ntrês\n");
    a.escrever("pages/y.md", "igual\n");
    sync(&b, &id);
    a.escrever("pages/x.md", "UM\ndois\ntrês\n");
    b.escrever("pages/x.md", "um\ndois\nTRÊS\n");
    a.escrever("pages/y.md", "da mesa\n");
    b.escrever("pages/y.md", "do note\n");
    let r = sync(&b, &id);
    assert_eq!(r.mesclados, ["pages/x.md"]);
    assert_eq!(a.ler("pages/x.md").unwrap(), "UM\ndois\nTRÊS\n");
    assert_eq!(b.ler("pages/x.md"), a.ler("pages/x.md"));
    let copia = "pages/y (conflito de mesa 2026-12-03).md";
    assert_eq!(r.conflitos, [copia]);
    // Nada se perde: as duas versões nos dois lados.
    for m in [&a, &b] {
        assert_eq!(m.ler("pages/y.md").unwrap(), "do note\n");
        assert_eq!(m.ler(copia).unwrap(), "da mesa\n");
    }
    assert!(sync(&b, &id).nada());
}

#[test]
fn apagar_propaga_mas_mudanca_ganha_de_apagamento() {
    let (a, b, _srv, id) = par();
    a.escrever("pages/vai.md", "x\n");
    a.escrever("pages/fica.md", "x\n");
    a.escrever("pages/sub/fundo.md", "x\n");
    sync(&b, &id);
    std::fs::remove_file(b.raiz.join("pages/vai.md")).unwrap();
    std::fs::remove_file(b.raiz.join("pages/fica.md")).unwrap();
    std::fs::remove_file(a.raiz.join("pages/sub/fundo.md")).unwrap();
    a.escrever("pages/fica.md", "mudei\n");
    let r = sync(&b, &id);
    assert_eq!(r.apagados_la, ["pages/vai.md"]);
    assert_eq!(r.apagados_aqui, ["pages/sub/fundo.md"]);
    assert!(!b.raiz.join("pages/sub").exists(), "a pasta vazia vai junto");
    assert_eq!(b.ler("pages/fica.md").unwrap(), "mudei\n");
    assert_eq!(a.arquivos(), b.arquivos());
}

#[test]
fn registro_jsonl_soma_as_linhas_dos_dois() {
    let (a, b, _srv, id) = par();
    a.escrever(".anotadinho/decisoes.jsonl", "{\"a\":1}\n");
    sync(&b, &id);
    a.escrever(".anotadinho/decisoes.jsonl", "{\"a\":1}\n{\"mesa\":2}\n");
    b.escrever(".anotadinho/decisoes.jsonl", "{\"a\":1}\n{\"note\":3}\n");
    let r = sync(&b, &id);
    assert_eq!(r.mesclados, [".anotadinho/decisoes.jsonl"]);
    let t = a.ler(".anotadinho/decisoes.jsonl").unwrap();
    assert!(t.contains("mesa") && t.contains("note") && t.starts_with("{\"a\":1}\n"), "{t}");
}

#[test]
fn vault_que_sumiu_nao_esvazia_o_outro() {
    let (a, b, _srv, id) = par();
    for i in 0..30 {
        a.escrever(&format!("pages/p{i}.md"), "x\n");
    }
    sync(&b, &id);
    // O pendrive saiu: do ponto de vista do manifesto, "apaguei tudo".
    std::fs::remove_dir_all(b.raiz.join("pages")).unwrap();
    let erro = sincronizar(&b.raiz, &id, None, 0, QUANDO).unwrap_err();
    assert!(erro.contains("recusada"), "{erro}");
    assert_eq!(a.arquivos().len(), 30);
}

#[test]
fn sem_par_ou_com_codigo_errado_nao_entra() {
    let (a, b) = (Maquina::nova("mesa"), Maquina::nova("intruso"));
    let srv = Servidor::iniciar(a.raiz.clone(), 0).unwrap();
    let endereco = format!("127.0.0.1:{}", srv.porta);
    // Sem convite aberto.
    assert!(parear(&b.raiz, &endereco, "ABCDE-FGHJK", 0).unwrap_err().contains("convite"));
    // Três chutes errados queimam o convite, mesmo que o quarto acerte.
    let certo = srv.convidar();
    for _ in 0..3 {
        assert!(parear(&b.raiz, &endereco, "ABCDE-FGHJK", 0).is_err());
    }
    assert!(parear(&b.raiz, &endereco, &certo, 0).is_err());
    assert!(Estado::do_vault(&a.raiz).pares().is_empty());
    // Um par forjado (segredo inventado) não sincroniza.
    let eu = Estado::do_vault(&a.raiz).dispositivo().unwrap();
    Estado::do_vault(&b.raiz)
        .guardar_par(anotadinho_sync::Par { id: eu.id, nome: "mesa".into(), segredo: "AAAA".into(), endereco: Some(endereco), ultima: None })
        .unwrap();
    assert!(sincronizar(&b.raiz, "mesa", None, 0, QUANDO).is_err());
}

#[test]
fn o_servidor_recusa_caminho_fora_do_vault_e_escrita_sobre_mudanca() {
    let raiz = tempfile::TempDir::new().unwrap();
    let r: &Path = raiz.path();
    std::fs::write(r.join("a.md"), "x").unwrap();
    let g = |c: &str, antes: Option<String>| anotadinho_sync::canal::Gravacao { caminho: c.into(), conteudo: "eQ==".into(), antes };
    let recusados = anotadinho_sync::servidor::aplicar(
        r,
        vec![g("../fora.md", None), g(".anotadinho/sync/pares.json", None), g("a.md", Some("hash-velho".into())), g("b.md", None)],
        vec![("a.md".into(), "outro-hash".into())],
    );
    assert_eq!(recusados, ["../fora.md", ".anotadinho/sync/pares.json", "a.md", "a.md"]);
    assert!(!r.parent().unwrap().join("fora.md").exists());
    assert_eq!(std::fs::read_to_string(r.join("b.md")).unwrap(), "y");
}

#[test]
fn o_segredo_dos_pares_nao_entra_no_git() {
    let (a, _b, _srv, _id) = par();
    let ignorar = a.raiz.join(".anotadinho/sync/.gitignore");
    assert_eq!(std::fs::read_to_string(ignorar).unwrap().lines().last(), Some("*"));
    let git = std::process::Command::new("git").args(["init", "-q"]).current_dir(&a.raiz).status();
    if git.is_ok_and(|s| s.success()) {
        let saida = std::process::Command::new("git").args(["status", "--porcelain", "--untracked-files=all"]).current_dir(&a.raiz).output().unwrap();
        let s = String::from_utf8_lossy(&saida.stdout);
        assert!(!s.contains("pares.json"), "{s}");
    }
}
