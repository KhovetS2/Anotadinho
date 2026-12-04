//! Sincronizar o vault entre máquinas (ciclo 540): a decisão, sem disco
//! nem rede.
//!
//! Cada lado tem um MANIFESTO (caminho → hash do conteúdo). Os dois guardam
//! também a BASE: o manifesto do fim da última sincronização entre eles.
//! Comparar cada lado com a base diz quem mudou o quê — sem relógio, que em
//! duas máquinas nunca concorda.
//!
//! A regra que não se negocia: nada se perde. Mudança contra apagamento,
//! vence a mudança; dois lados mudando o mesmo arquivo viram mescla ou, se
//! não der, uma cópia "(conflito de …)" ao lado.

use std::collections::{BTreeMap, BTreeSet};

/// Caminho relativo ao vault → hash do conteúdo.
pub type Manifesto = BTreeMap<String, String>;

/// O que fazer com um caminho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Acao {
    /// O remoto mudou ou criou: trazer pra cá.
    Puxar,
    /// Daqui pro remoto.
    Empurrar,
    /// O remoto apagou e aqui ninguém mexeu.
    ApagarLocal,
    /// Aqui apagou e lá ninguém mexeu.
    ApagarRemoto,
    /// Os dois mudaram: tentar a mescla (texto), senão conflito.
    Divergiu,
}

/// O plano inteiro, em ordem de caminho.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plano {
    pub acoes: Vec<(String, Acao)>,
}

impl Plano {
    pub fn contar(&self, a: &Acao) -> usize {
        self.acoes.iter().filter(|(_, x)| x == a).count()
    }
}

/// Decide, caminho a caminho. `base` é a parte da base em que os DOIS lados
/// concordam: o que só um lembra não serve de referência.
pub fn planejar(local: &Manifesto, remoto: &Manifesto, base: &Manifesto) -> Plano {
    let caminhos: BTreeSet<&String> = local.keys().chain(remoto.keys()).collect();
    let mut acoes = Vec::new();
    for c in caminhos {
        let (l, r, b) = (local.get(c), remoto.get(c), base.get(c));
        let acao = if l == r {
            continue;
        } else if l == b {
            if r.is_none() { Acao::ApagarLocal } else { Acao::Puxar }
        } else if r == b {
            if l.is_none() { Acao::ApagarRemoto } else { Acao::Empurrar }
        } else if l.is_none() {
            // Apagou aqui, mudou lá: a mudança é trabalho de alguém.
            Acao::Puxar
        } else if r.is_none() {
            Acao::Empurrar
        } else {
            Acao::Divergiu
        };
        acoes.push((c.clone(), acao));
    }
    Plano { acoes }
}

/// A base que os dois lembram igual.
pub fn base_comum(minha: &Manifesto, dele: &Manifesto) -> Manifesto {
    minha.iter().filter(|(c, h)| dele.get(*c) == Some(*h)).map(|(c, h)| (c.clone(), h.clone())).collect()
}

/// Recusa o plano que apagaria uma fatia grande do vault de uma vez.
///
/// É a assinatura de pasta desmontada, pendrive fora ou vault trocado: do
/// ponto de vista do manifesto, "sumiu tudo" é igual a "apaguei tudo", e
/// propagar isso esvaziaria o outro lado.
pub fn conferir_apagamentos(plano: &Plano, base: &Manifesto) -> Result<(), String> {
    let teto = (base.len() / 2).max(10);
    for (acao, onde) in [(Acao::ApagarRemoto, "na outra máquina"), (Acao::ApagarLocal, "aqui")] {
        let n = plano.contar(&acao);
        if n > teto {
            return Err(format!(
                "a sincronização apagaria {n} de {} arquivos {onde} — recusada. Se foi de propósito, apague em partes menores",
                base.len()
            ));
        }
    }
    Ok(())
}

/// Fica de fora da sincronização: estado desta máquina, caches que se
/// refazem e lixo de sistema.
pub fn fora_da_sincronia(caminho: &str) -> bool {
    let c = caminho.replace('\\', "/");
    const PASTAS: &[&str] = &[".git/", ".anotadinho/sync/", ".trash/"];
    const ARQUIVOS: &[&str] = &[".anotadinho/index.json", ".anotadinho/mcp.json"];
    let nome = c.rsplit('/').next().unwrap_or(&c);
    PASTAS.iter().any(|p| c.starts_with(p) || c == p.trim_end_matches('/'))
        || ARQUIVOS.contains(&c.as_str())
        || nome == ".trava"
        || nome == ".DS_Store"
        || nome == "Thumbs.db"
        || nome == "desktop.ini"
        || nome.ends_with(".sync-tmp")
        || nome.ends_with('~')
}

/// O caminho que veio da rede é um lugar dentro do vault?
///
/// O outro lado é autenticado, mas um erro dele não pode escrever fora da
/// pasta (`../.bashrc`) nem dentro do estado desta máquina.
pub fn caminho_aceitavel(caminho: &str) -> bool {
    let c = caminho.trim();
    !c.is_empty()
        && !c.starts_with('/')
        && !c.starts_with('\\')
        && c.chars().nth(1) != Some(':')
        && !c.split(['/', '\\']).any(|p| p == ".." || p == "." || p.is_empty())
        && !c.contains('\0')
        && !fora_da_sincronia(c)
}

/// Como juntar duas versões de um arquivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Juncao {
    /// Mescla de três vias por linha (`mescla::mesclar`).
    Texto,
    /// Registro de linhas que só crescem: a união.
    Linhas,
    /// Binário ou estruturado: não junta, vira cópia de conflito.
    Nenhuma,
}

pub fn juncao(caminho: &str) -> Juncao {
    let ext = caminho.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "md" | "txt" | "markdown" => Juncao::Texto,
        "jsonl" => Juncao::Linhas,
        _ => Juncao::Nenhuma,
    }
}

/// Junta dois registros `.jsonl`: as linhas de `a`, depois as de `b` que
/// `a` não tem. Duas máquinas acrescentando no fim não é conflito.
pub fn unir_linhas(a: &str, b: &str) -> String {
    let vistas: BTreeSet<&str> = a.lines().collect();
    let mut fora = a.to_string();
    if !fora.is_empty() && !fora.ends_with('\n') {
        fora.push('\n');
    }
    for l in b.lines().filter(|l| !vistas.contains(l)) {
        fora.push_str(l);
        fora.push('\n');
    }
    fora
}

/// Onde mora a versão que não ficou no lugar: `pages/x (conflito de
/// notebook 2026-12-03).md`. O caminho livre é escolhido por quem chama
/// (`ocupado`).
pub fn nome_de_conflito(caminho: &str, maquina: &str, data: &str, ocupado: impl Fn(&str) -> bool) -> String {
    let (pasta, nome) = match caminho.rsplit_once('/') {
        Some((p, n)) => (format!("{p}/"), n),
        None => (String::new(), caminho),
    };
    let (raiz, ext) = match nome.rsplit_once('.') {
        Some((r, e)) if !r.is_empty() => (r, format!(".{e}")),
        _ => (nome, String::new()),
    };
    let maquina: String = maquina.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '\0')).collect();
    let mut n = 1;
    loop {
        let sufixo = if n == 1 { String::new() } else { format!(" {n}") };
        let c = format!("{pasta}{raiz} (conflito de {maquina} {data}{sufixo}){ext}");
        if !ocupado(&c) {
            return c;
        }
        n += 1;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn m(pares: &[(&str, &str)]) -> Manifesto {
        pares.iter().map(|(c, h)| (c.to_string(), h.to_string())).collect()
    }

    #[test]
    fn quem_mudou_sozinho_vence() {
        let base = m(&[("a", "1"), ("b", "1"), ("c", "1"), ("d", "1")]);
        let local = m(&[("a", "2"), ("b", "1"), ("d", "1"), ("novo", "x")]);
        let remoto = m(&[("a", "1"), ("b", "9"), ("c", "1"), ("outro", "y")]);
        let p = planejar(&local, &remoto, &base);
        assert_eq!(
            p.acoes,
            [
                ("a".into(), Acao::Empurrar),
                ("b".into(), Acao::Puxar),
                ("c".into(), Acao::ApagarRemoto),
                ("d".into(), Acao::ApagarLocal),
                ("novo".into(), Acao::Empurrar),
                ("outro".into(), Acao::Puxar),
            ]
        );
    }

    #[test]
    fn mudanca_ganha_de_apagamento_e_os_dois_mudando_diverge() {
        let base = m(&[("a", "1"), ("b", "1"), ("c", "1")]);
        let local = m(&[("b", "2"), ("c", "2")]);
        let remoto = m(&[("a", "2"), ("c", "3")]);
        let p = planejar(&local, &remoto, &base);
        assert_eq!(p.acoes, [("a".into(), Acao::Puxar), ("b".into(), Acao::Empurrar), ("c".into(), Acao::Divergiu)]);
        // Sem base (primeira vez), conteúdo diferente diverge — nunca sobrescreve.
        let p = planejar(&m(&[("x", "1")]), &m(&[("x", "2")]), &Manifesto::new());
        assert_eq!(p.acoes, [("x".into(), Acao::Divergiu)]);
    }

    #[test]
    fn base_que_so_um_lembra_nao_conta() {
        let comum = base_comum(&m(&[("a", "1"), ("b", "1")]), &m(&[("a", "1"), ("b", "2")]));
        assert_eq!(comum, m(&[("a", "1")]));
    }

    #[test]
    fn apagar_meio_vault_e_recusado() {
        let base: Manifesto = (0..40).map(|i| (format!("p{i}"), "1".to_string())).collect();
        let vazio = Manifesto::new();
        let p = planejar(&vazio, &base, &base);
        assert!(conferir_apagamentos(&p, &base).unwrap_err().contains("40 de 40"));
        // Poucos, passa.
        let quase: Manifesto = base.iter().skip(3).map(|(c, h)| (c.clone(), h.clone())).collect();
        assert!(conferir_apagamentos(&planejar(&quase, &base, &base), &base).is_ok());
    }

    #[test]
    fn caminhos_perigosos_e_estado_local_ficam_de_fora() {
        for ruim in ["../x.md", "/etc/x", "C:\\x", "a/../b", ".anotadinho/sync/pares.json", ".git/config", "a//b", ""] {
            assert!(!caminho_aceitavel(ruim), "{ruim}");
        }
        for bom in ["pages/a.md", "assets/img.png", ".anotadinho/propostas/p.json", ".anotadinho/decisoes.jsonl"] {
            assert!(caminho_aceitavel(bom), "{bom}");
        }
        assert!(fora_da_sincronia(".anotadinho/index.json") && fora_da_sincronia("pages/a.md.sync-tmp"));
    }

    #[test]
    fn nome_de_conflito_e_uniao_de_linhas() {
        let c = nome_de_conflito("pages/a.md", "note/book", "2026-12-03", |_| false);
        assert_eq!(c, "pages/a (conflito de notebook 2026-12-03).md");
        let c = nome_de_conflito("LEIAME", "pc", "2026-12-03", |x| x == "LEIAME (conflito de pc 2026-12-03)");
        assert_eq!(c, "LEIAME (conflito de pc 2026-12-03 2)");
        assert_eq!(unir_linhas("a\nb\n", "a\nc\nb\nd\n"), "a\nb\nc\nd\n");
        assert_eq!(juncao("x.MD"), Juncao::Texto);
        assert_eq!(juncao("x.png"), Juncao::Nenhuma);
    }
}
