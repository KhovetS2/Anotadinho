//! A entrada da fila de propostas (ciclos 204 e 537).
//!
//! Desde o 537, pedidos pra mesma página se SOMAM numa proposta só. Antes
//! cada um carregava a página inteira, escrita em cima da mesma foto do
//! disco: aplicar os três gravava um por cima do outro e só o último ficava.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anotadinho_core::mescla::{self, Troca};
use anotadinho_core::proposta::{Operacao, Proposta, PASTA};

use crate::{handle_ler_permissoes, projeto::proposta_nova};

/// Por que uma proposta velha não entra sozinha.
pub(crate) const PAGINA_MUDOU: &str =
    "a página mudou no mesmo trecho desde a proposta — edite antes de aplicar, ou recuse e peça de novo";

/// O que `propor` fez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposto {
    pub id: String,
    /// Somou-se a uma proposta que já esperava revisão.
    pub unida: bool,
}

fn arquivo(vault: &str, id: &str, extensao: &str) -> PathBuf {
    Path::new(vault).join(anotadinho_core::proposta::arquivo(id, extensao))
}

/// A página como estava quando a proposta foi escrita. Fica num arquivo ao
/// lado, e não no JSON, pra não dobrar o tamanho do que o agente lista.
fn ler_base(vault: &str, id: &str) -> Option<String> {
    std::fs::read_to_string(arquivo(vault, id, "base")).ok()
}

/// Tira a proposta da fila. `false` se ela já não estava lá.
pub(crate) fn apagar(vault: &str, id: &str) -> bool {
    let _ = std::fs::remove_file(arquivo(vault, id, "base"));
    std::fs::remove_file(arquivo(vault, id, "json")).is_ok()
}

/// Leva a fila junto quando páginas mudam de lugar (ciclo 538): alvo,
/// origem, conteúdo e a base guardada passam a falar do nome novo.
pub(crate) fn mudar_de_lugar(
    vault: &str,
    destino: &dyn Fn(&str) -> String,
    reescrever: &dyn Fn(&str, &str) -> String,
) -> Result<(), String> {
    for mut p in ler_todas(vault)? {
        // A própria proposta de mover não se reescreve.
        if p.operacao == Operacao::Mover {
            continue;
        }
        let base = ler_base(vault, &p.id);
        let alvo = destino(&p.alvo);
        let conteudo = reescrever(&alvo, &p.conteudo);
        let base_nova = base.as_deref().map(|b| reescrever(&alvo, b));
        if alvo == p.alvo && conteudo == p.conteudo && base_nova == base {
            continue;
        }
        p.alvo = alvo;
        p.conteudo = conteudo;
        gravar(vault, &p, base_nova.as_deref())?;
    }
    Ok(())
}

/// Uma mudança que só move: a página vai como estiver na hora, e não como
/// estava quando a proposta foi escrita.
pub(crate) fn so_move(vault: &str, p: &Proposta) -> bool {
    ler_base(vault, &p.id).is_some_and(|b| b == p.conteudo)
}

/// As propostas como estão gravadas.
pub(crate) fn ler_todas(vault: &str) -> Result<Vec<Proposta>, String> {
    let pasta = Path::new(vault).join(PASTA);
    if !pasta.exists() {
        return Ok(Vec::new());
    }
    let mut out: Vec<Proposta> = std::fs::read_dir(&pasta)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
        // Proposta ilegível é PULADA, não fatal: uma sozinha corrompida
        // não pode esconder as outras da revisão.
        .filter_map(|e| serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok())
        .collect();
    out.sort_by(|a, b| b.quando.cmp(&a.quando));
    Ok(out)
}

/// Traz a proposta pra cima da página de agora. `false` quando as duas
/// mudaram o mesmo trecho — aí o conteúdo fica como o agente escreveu.
pub(crate) fn rebasear(vault: &str, p: &mut Proposta) -> bool {
    if p.operacao != Operacao::Substituir {
        return true;
    }
    let (Some(base), Ok(disco)) = (ler_base(vault, &p.id), std::fs::read_to_string(Path::new(vault).join(&p.alvo))) else {
        return true;
    };
    if disco == base {
        return true;
    }
    match mescla::mesclar(&base, &disco, &p.conteudo) {
        Some(m) => {
            p.conteudo = m;
            true
        }
        None => false,
    }
}

/// Um pedido por vez na fila: o agente dispara várias chamadas juntas, e
/// ler, somar e gravar sem trava perderia uma delas.
struct Trava(PathBuf);

impl Trava {
    fn pegar(vault: &str) -> Result<Self, String> {
        let pasta = Path::new(vault).join(PASTA);
        std::fs::create_dir_all(&pasta).map_err(|e| format!("erro criando {}: {e}", pasta.display()))?;
        let caminho = pasta.join(".trava");
        for _ in 0..500 {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&caminho) {
                Ok(_) => return Ok(Self(caminho)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // Processo morto no meio não pode travar a fila pra sempre.
                    let velha = std::fs::metadata(&caminho)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|m| m.elapsed().ok())
                        .is_some_and(|d| d > Duration::from_secs(30));
                    if velha {
                        let _ = std::fs::remove_file(&caminho);
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => return Err(format!("erro travando a fila de propostas: {e}")),
            }
        }
        Err("a fila de propostas está ocupada — tente de novo".into())
    }
}

impl Drop for Trava {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A proposta pendente com que um pedido novo se soma, se houver. Lotes
/// de nomes diferentes são decisões diferentes, e ficam separados.
fn pendente_para(vault: &str, alvo: &str, lote: Option<&str>) -> Result<Option<Proposta>, String> {
    Ok(ler_todas(vault)?
        .into_iter()
        .filter(|p| p.alvo == alvo && p.operacao != Operacao::Mover)
        .filter(|p| match (p.lote.as_deref(), lote) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        })
        .max_by(|a, b| a.quando.cmp(&b.quando).then(a.id.cmp(&b.id))))
}

fn gravar(vault: &str, p: &Proposta, base: Option<&str>) -> Result<(), String> {
    let json = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
    std::fs::write(arquivo(vault, &p.id, "json"), json).map_err(|e| format!("erro gravando proposta: {e}"))?;
    match base {
        Some(b) => std::fs::write(arquivo(vault, &p.id, "base"), b).map_err(|e| format!("erro gravando proposta: {e}")),
        None => {
            let _ = std::fs::remove_file(arquivo(vault, &p.id, "base"));
            Ok(())
        }
    }
}

fn conferir(vault: &str, proposta: &Proposta) -> Result<(), String> {
    let raiz = Path::new(vault);
    // As permissões do vault decidem ANTES da revisão (ciclo 405): o que
    // está fora do alcance do agente não chega nem a virar proposta.
    let permissoes = handle_ler_permissoes(vault.to_string())?;
    if !permissoes.pode_propor(&proposta.alvo) {
        return Err(permissoes.motivo(&proposta.alvo));
    }
    let existe = raiz.join(&proposta.alvo).exists();
    // Mover precisa de dois estados do disco (ciclo 438): quem sai tem
    // que existir agora, senão a proposta nasce impossível.
    let existe_origem = proposta.origem.as_deref().map(|o| raiz.join(o).exists()).unwrap_or(false);
    match proposta.validar_com_origem(existe, existe_origem) {
        Some(r) => Err(r.mensagem()),
        None => Ok(()),
    }
}

/// `refazer`: o conteúdo novo já parte do pendente (ou o descarta), então
/// entra no lugar dele sem mesclar.
fn propor_travado(vault: &str, mut proposta: Proposta, refazer: bool) -> Result<Proposto, String> {
    conferir(vault, &proposta)?;
    if proposta.operacao == Operacao::Mover {
        let origem = proposta.origem.as_deref().and_then(|o| std::fs::read_to_string(Path::new(vault).join(o)).ok());
        return nova(vault, &mut proposta, origem.as_deref());
    }
    let disco = std::fs::read_to_string(Path::new(vault).join(&proposta.alvo)).ok();
    let Some(mut pendente) = pendente_para(vault, &proposta.alvo, proposta.lote.as_deref())? else {
        return nova(vault, &mut proposta, disco.as_deref());
    };
    if refazer {
        pendente.conteudo = proposta.conteudo;
    } else if pendente.conteudo != proposta.conteudo {
        let id = pendente.id.clone();
        let conflito = format!(
            "já há uma proposta pendente pra {} ({id}) que muda o mesmo trecho. Mande só os trechos que mudam, \
             ou repita com `refazer` e o conteúdo completo, incluindo o que a pendente trazia",
            proposta.alvo
        );
        if !rebasear(vault, &mut pendente) {
            return Err(conflito);
        }
        pendente.conteudo = mescla::mesclar(disco.as_deref().unwrap_or(""), &pendente.conteudo, &proposta.conteudo)
            .ok_or(conflito)?;
    } else {
        rebasear(vault, &mut pendente);
    }
    let motivo = proposta.motivo.trim();
    if !motivo.is_empty() && !pendente.motivo.contains(motivo) {
        pendente.motivo = [pendente.motivo.trim(), motivo].into_iter().filter(|m| !m.is_empty()).collect::<Vec<_>>().join(" · ");
    }
    pendente.quando = proposta.quando;
    pendente.operacao = proposta.operacao;
    pendente.lote = pendente.lote.or(proposta.lote);
    // A crítica era sobre outro texto.
    pendente.revisao = None;
    conferir(vault, &pendente)?;
    gravar(vault, &pendente, disco.as_deref())?;
    Ok(Proposto { id: pendente.id, unida: true })
}

fn nova(vault: &str, proposta: &mut Proposta, disco: Option<&str>) -> Result<Proposto, String> {
    // O id é alvo + segundo: duas propostas da mesma página no mesmo
    // segundo caíam no mesmo arquivo, e a primeira sumia (ciclo 534).
    let base = proposta.id.clone();
    let mut n = 1;
    while arquivo(vault, &proposta.id, "json").exists() {
        n += 1;
        proposta.id = format!("{base}-{n}");
    }
    gravar(vault, proposta, disco)?;
    Ok(Proposto { id: proposta.id.clone(), unida: false })
}

/// Grava uma proposta pra revisão humana, em vez de escrever a página.
///
/// É o que separa "o agente mexeu no meu vault" de "o agente sugeriu e
/// eu aprovei". A proposta chega já validada — caminho dentro do vault,
/// estado coerente e embeds conferidos — pra a revisão ser sobre o
/// CONTEÚDO, não sobre se aquilo sequer é aplicável.
pub fn handle_propor(vault_path: String, proposta: Proposta) -> Result<String, String> {
    handle_propor_com(vault_path, proposta, false).map(|p| p.id)
}

/// Como `handle_propor`, dizendo se o pedido se somou a outro (ciclo 537).
pub fn handle_propor_com(vault_path: String, proposta: Proposta, refazer: bool) -> Result<Proposto, String> {
    // Caminho que escapa do vault não pode nem chegar a criar a fila.
    conferir(&vault_path, &proposta)?;
    let _trava = Trava::pegar(&vault_path)?;
    propor_travado(&vault_path, proposta, refazer)
}

/// Propõe só os trechos que mudam (ciclo 537). Eles valem sobre o que a
/// página VAI ser: o conteúdo pendente, quando já há proposta pra ela.
pub fn handle_propor_trechos(
    vault_path: String,
    alvo: String,
    trocas: Vec<Troca>,
    motivo: String,
    autor: String,
    quando: String,
    lote: Option<String>,
) -> Result<Proposto, String> {
    let mut proposta = proposta_nova(&vault_path, &autor, alvo, String::new(), motivo, quando, lote);
    // Confere caminho e permissão antes de ler qualquer coisa.
    let permissoes = handle_ler_permissoes(vault_path.clone())?;
    if let Some(r) = proposta.validar(proposta.operacao == Operacao::Substituir) {
        return Err(r.mensagem());
    }
    if !permissoes.pode_propor(&proposta.alvo) {
        return Err(permissoes.motivo(&proposta.alvo));
    }
    let _trava = Trava::pegar(&vault_path)?;
    let pendente = pendente_para(&vault_path, &proposta.alvo, proposta.lote.as_deref())?;
    let (texto, sobre) = match pendente {
        Some(mut p) => {
            if !rebasear(&vault_path, &mut p) {
                return Err(format!(
                    "a proposta pendente {} não combina mais com a página — peça pra pessoa decidir sobre ela primeiro",
                    p.id
                ));
            }
            let sobre = format!(" (os trechos valem sobre a proposta pendente {}, que já mudou esta página)", p.id);
            (p.conteudo, sobre)
        }
        None => {
            let disco = std::fs::read_to_string(Path::new(&vault_path).join(&proposta.alvo))
                .map_err(|_| format!("{} não existe: pra criar, mande o conteúdo inteiro", proposta.alvo))?;
            (disco, String::new())
        }
    };
    proposta.conteudo = mescla::aplicar_trocas(&texto, &trocas).map_err(|e| format!("{e}{sobre}"))?;
    propor_travado(&vault_path, proposta, true)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{handle_aplicar_lote, handle_aplicar_proposta, handle_listar_propostas, handle_recusar_proposta};

    const PAGINA: &str = "---\ntitle: A\n---\num\ndois\ntrês\nquatro\n";

    fn vault() -> (tempfile::TempDir, String) {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("pages")).unwrap();
        std::fs::write(dir.path().join("pages/a.md"), PAGINA).unwrap();
        let v = dir.path().to_string_lossy().to_string();
        (dir, v)
    }

    fn trechos(v: &str, antigo: &str, novo: &str, lote: Option<&str>) -> Result<Proposto, String> {
        let troca = Troca { antigo: antigo.into(), novo: novo.into() };
        handle_propor_trechos(v.into(), "pages/a.md".into(), vec![troca], format!("trocar {antigo}"), "t".into(), "2026-11-30 10:00".into(), lote.map(str::to_string))
    }

    fn inteira(v: &str, conteudo: &str) -> Result<Proposto, String> {
        let p = proposta_nova(v, "t", "pages/a.md".into(), conteudo.into(), String::new(), "2026-11-30 10:00".into(), None);
        handle_propor_com(v.into(), p, false)
    }

    fn pagina(v: &str) -> String {
        std::fs::read_to_string(Path::new(v).join("pages/a.md")).unwrap()
    }

    #[test]
    fn tres_pedidos_na_mesma_pagina_entram_juntos() {
        // O caso que motivou o ciclo: três mudanças, uma apagava a outra.
        let (_g, v) = vault();
        let a = trechos(&v, "um", "UM", None).unwrap();
        let b = trechos(&v, "três", "TRÊS", None).unwrap();
        // E uma página inteira escrita em cima do disco, sem ver as outras.
        let c = inteira(&v, &PAGINA.replace("quatro", "QUATRO")).unwrap();
        assert!(!a.unida && b.unida && c.unida);
        assert_eq!((&b.id, &c.id), (&a.id, &a.id));
        let fila = handle_listar_propostas(v.clone()).unwrap();
        assert_eq!(fila.len(), 1);
        assert_eq!(fila[0].motivo, "trocar um · trocar três");
        handle_aplicar_proposta(v.clone(), a.id.clone()).unwrap();
        assert_eq!(pagina(&v), "---\ntitle: A\n---\nUM\ndois\nTRÊS\nQUATRO\n");
        assert!(!arquivo(&v, &a.id, "base").exists());
    }

    #[test]
    fn o_mesmo_trecho_e_recusado_e_refazer_substitui() {
        let (_g, v) = vault();
        let a = inteira(&v, &PAGINA.replace("dois", "2")).unwrap();
        let erro = inteira(&v, &PAGINA.replace("dois", "II")).unwrap_err();
        assert!(erro.contains(&a.id), "{erro}");
        // Por trechos, o antigo já não está lá, e a mensagem diz por quê.
        let erro = trechos(&v, "dois", "II", None).unwrap_err();
        assert!(erro.contains("proposta pendente"), "{erro}");
        let p = proposta_nova(&v, "t", "pages/a.md".into(), PAGINA.replace("dois", "II"), String::new(), "2026-11-30 10:01".into(), None);
        assert!(handle_propor_com(v.clone(), p, true).unwrap().unida);
        handle_aplicar_proposta(v.clone(), a.id).unwrap();
        assert!(pagina(&v).contains("\nII\n"));
    }

    #[test]
    fn mudanca_da_pessoa_no_meio_do_caminho_sobrevive() {
        let (_g, v) = vault();
        let a = trechos(&v, "um", "UM", None).unwrap();
        std::fs::write(Path::new(&v).join("pages/a.md"), PAGINA.replace("quatro", "meu")).unwrap();
        // O que se revisa já mostra as duas.
        let conteudo = handle_listar_propostas(v.clone()).unwrap()[0].conteudo.clone();
        assert!(conteudo.contains("UM") && conteudo.contains("meu"), "{conteudo}");
        handle_aplicar_proposta(v.clone(), a.id).unwrap();
        assert!(pagina(&v).contains("UM") && pagina(&v).contains("meu"));
    }

    #[test]
    fn conflito_com_a_pessoa_nao_grava_e_mantem_a_proposta() {
        let (_g, v) = vault();
        let a = trechos(&v, "um", "UM", None).unwrap();
        std::fs::write(Path::new(&v).join("pages/a.md"), PAGINA.replace("um", "meu um")).unwrap();
        let erro = handle_aplicar_proposta(v.clone(), a.id.clone()).unwrap_err();
        assert_eq!(erro, PAGINA_MUDOU);
        assert!(pagina(&v).contains("meu um"));
        assert_eq!(handle_listar_propostas(v.clone()).unwrap().len(), 1);
        handle_recusar_proposta(v.clone(), a.id.clone()).unwrap();
        assert!(!arquivo(&v, &a.id, "base").exists());
    }

    #[test]
    fn lotes_diferentes_ficam_separados_e_um_nao_apaga_o_outro() {
        let (_g, v) = vault();
        let a = trechos(&v, "um", "UM", Some("x")).unwrap();
        let b = trechos(&v, "quatro", "QUATRO", Some("y")).unwrap();
        assert!(!b.unida);
        handle_aplicar_proposta(v.clone(), a.id).unwrap();
        handle_aplicar_lote(v.clone(), "y".into()).unwrap();
        assert!(pagina(&v).contains("UM") && pagina(&v).contains("QUATRO"));
    }

    #[test]
    fn pedidos_simultaneos_nao_se_perdem() {
        let (_g, v) = vault();
        let fios: Vec<_> = ["um", "dois", "três", "quatro"]
            .into_iter()
            .map(|palavra| {
                let v = v.clone();
                std::thread::spawn(move || trechos(&v, palavra, &palavra.to_uppercase(), None).unwrap())
            })
            .collect();
        for f in fios {
            f.join().unwrap();
        }
        let fila = handle_listar_propostas(v).unwrap();
        assert_eq!(fila.len(), 1);
        assert!(fila[0].conteudo.ends_with("UM\nDOIS\nTRÊS\nQUATRO\n"), "{}", fila[0].conteudo);
    }

    #[test]
    fn trecho_em_pagina_que_nao_existe_pede_o_conteudo() {
        let (_g, v) = vault();
        let erro = handle_propor_trechos(v.clone(), "pages/z.md".into(), vec![Troca { antigo: "a".into(), novo: "b".into() }], String::new(), "t".into(), "2026-11-30 10:00".into(), None).unwrap_err();
        assert!(erro.contains("conteúdo inteiro"), "{erro}");
        let erro = handle_propor_trechos(v, "../fora.md".into(), Vec::new(), String::new(), "t".into(), "2026-11-30 10:00".into(), None).unwrap_err();
        assert!(erro.contains("fora do vault"), "{erro}");
    }
}
