//! Trocar o número de uma tarefa (ciclo 538).
//!
//! O número está no nome do arquivo, e dele saem os nomes das conversas da
//! tarefa e do revisor, o `depende:` de outras tarefas e os links. Renomear
//! só o arquivo deixava a conversa pra trás — e, com duas tarefas de mesmo
//! número, as duas dividindo uma.

use std::path::Path;

use anotadinho_core::projeto::{self, EtapaTarefa, Tarefa};
use anotadinho_core::proposta::{Operacao, Proposta};
use anotadinho_core::MarkdownCodec;
use serde::{Deserialize, Serialize};

use crate::projeto::{nomes_ocupados, proposta_nova};
use crate::{handle_read_page, handle_scan_vault, handle_tarefas_do_projeto, handle_write_page, propor};

/// O que a troca fez.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Renumerada {
    /// Onde a tarefa mora agora.
    pub caminho: String,
    pub numero: u32,
    /// Quantas outras páginas tiveram referência atualizada.
    pub paginas_atualizadas: usize,
    /// O que ficou por conta da pessoa.
    pub avisos: Vec<String>,
}

fn pasta_e_nome(caminho: &str) -> Option<(&str, &str)> {
    caminho.rsplit_once('/')
}

fn sem_md(caminho: &str) -> &str {
    caminho.strip_suffix(".md").unwrap_or(caminho)
}

/// O mesmo arquivo com outro número na frente.
fn com_numero(caminho: &str, numero: u32) -> Option<String> {
    let (pasta, nome) = pasta_e_nome(caminho)?;
    let resto = nome.trim_start_matches(|c: char| c.is_ascii_digit());
    Some(format!("{pasta}/{numero:03}{resto}"))
}

/// A mudança de `origem` pra `alvo` é só de número? Devolve o novo.
pub(crate) fn e_renumeracao(origem: &str, alvo: &str) -> Option<u32> {
    if !projeto::e_caminho_de_tarefa(origem) || origem == alvo {
        return None;
    }
    let numero = projeto::numero_do_caminho(alvo)?;
    (com_numero(origem, numero).as_deref() == Some(alvo)).then_some(numero)
}

/// Os arquivos da pasta (menos o próprio) que usam este número.
fn quem_usa(vault: &str, caminho: &str, numero: u32) -> Vec<String> {
    let Some((pasta, proprio)) = pasta_e_nome(caminho) else { return Vec::new() };
    std::fs::read_dir(Path::new(vault).join(pasta))
        .map(|it| it.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|n| n != proprio && projeto::numero_do_caminho(n) == Some(numero))
        .collect()
}

/// Troca `de` por `para` onde `de` aparece INTEIRO: `001-login` não pode
/// pegar `001-login-social`.
fn trocar_inteiro(texto: &str, de: &str, para: &str) -> String {
    let continua = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_');
    let mut fora = String::with_capacity(texto.len());
    let mut resto = 0;
    for (i, _) in texto.match_indices(de) {
        if i < resto || continua(texto[..i].chars().next_back()) || continua(texto[i + de.len()..].chars().next()) {
            continue;
        }
        fora.push_str(&texto[resto..i]);
        fora.push_str(para);
        resto = i + de.len();
    }
    fora.push_str(&texto[resto..]);
    fora
}

/// A tarefa e o número que ela vai ter, já conferidos.
fn conferir(vault: &str, caminho: &str, numero: Option<u32>) -> Result<(Tarefa, u32, String), String> {
    if !projeto::e_caminho_de_tarefa(caminho) {
        return Err(format!("{caminho} não é uma tarefa de projeto"));
    }
    let texto = handle_read_page(vault.to_string(), caminho.to_string())?;
    let tarefa = Tarefa::ler(caminho, &texto).ok_or_else(|| format!("{caminho} não é uma tarefa"))?;
    if tarefa.etapa == EtapaTarefa::Executando {
        return Err("a tarefa está em execução: espere terminar ou pare antes de trocar o número".into());
    }
    let pasta = projeto::pasta_das_tarefas(&tarefa.projeto);
    let numero = match numero {
        Some(0) => return Err("o número começa em 1".into()),
        Some(n) => n,
        None => projeto::proximo_numero(&nomes_ocupados(vault, &pasta)),
    };
    if numero == tarefa.numero {
        return Err(format!("a tarefa já é a {numero:03}"));
    }
    if let Some(outro) = quem_usa(vault, caminho, numero).first() {
        return Err(format!("o número {numero:03} já é de {outro}"));
    }
    let novo = com_numero(caminho, numero).ok_or_else(|| format!("{caminho}: caminho estranho"))?;
    Ok((tarefa, numero, novo))
}

fn mover(vault: &str, de: &str, para: &str) -> Result<(), String> {
    std::fs::rename(Path::new(vault).join(de), Path::new(vault).join(para)).map_err(|e| format!("não movi {de}: {e}"))
}

/// Troca o número de uma tarefa (`None`: o próximo livre) e leva junto o
/// que apontava pra ela.
pub fn handle_renumerar_tarefa(vault_path: String, caminho: String, numero: Option<u32>) -> Result<Renumerada, String> {
    let (tarefa, numero, novo) = conferir(&vault_path, &caminho, numero)?;
    let slug = tarefa.projeto.clone();
    let antigo = tarefa.numero;
    // Com outra tarefa no mesmo número, "depende: 1" não diz qual das duas.
    let gemeas = quem_usa(&vault_path, &caminho, antigo);
    let mut feito = Renumerada { caminho: novo.clone(), numero, ..Default::default() };

    // As conversas que são DESTA tarefa; as da gêmea ficam onde estão.
    let mut conversas: Vec<(String, String)> = Vec::new();
    type Caminho = fn(&str, u32) -> String;
    for (de_numero, chave) in [
        (projeto::caminho_da_conversa_da_tarefa as Caminho, "tarefa"),
        (projeto::caminho_da_conversa_da_revisao as Caminho, "revisao_de"),
    ] {
        let (de, para) = (de_numero(&slug, antigo), de_numero(&slug, numero));
        let Ok(texto) = handle_read_page(vault_path.clone(), de.clone()) else { continue };
        let dona = MarkdownCodec::split_frontmatter(&texto)
            .ok()
            .and_then(|(fm, _)| fm.extra.get(chave).and_then(|v| v.as_str()).map(str::to_string));
        let minha = match dona {
            Some(d) => d == caminho,
            None => gemeas.is_empty(),
        };
        if !minha {
            continue;
        }
        if Path::new(&vault_path).join(&para).exists() {
            feito.avisos.push(format!("{para} já existe: a conversa ficou em {de}"));
            continue;
        }
        conversas.push((de, para));
    }

    let paginas = handle_scan_vault(vault_path.clone())?;
    let stem = |c: &str| sem_md(c.rsplit('/').next().unwrap_or(c)).to_string();
    let (stem_antigo, stem_novo) = (stem(&caminho), stem(&novo));
    // Nome repetido em outro canto do vault: `[[001-login]]` fora do projeto
    // pode ser o outro.
    let stem_unico = !paginas.iter().any(|p| p.path != caminho && stem(&p.path) == stem_antigo);
    let raiz_do_projeto = format!("{}/{slug}/", projeto::PASTA);

    mover(&vault_path, &caminho, &novo)?;
    let mut movidas = vec![(caminho.clone(), novo.clone())];
    for (de, para) in conversas {
        match mover(&vault_path, &de, &para) {
            Ok(()) => movidas.push((de, para)),
            Err(e) => feito.avisos.push(e),
        }
    }

    let reescrever = |onde: &str, texto: &str| {
        let mut t = texto.to_string();
        for (de, para) in &movidas {
            t = trocar_inteiro(&t, sem_md(de), sem_md(para));
        }
        if stem_unico || onde.starts_with(&raiz_do_projeto) {
            t = trocar_inteiro(&t, &stem_antigo, &stem_novo);
        }
        // O título das conversas movidas leva o número.
        if movidas.iter().skip(1).any(|(_, para)| para == onde) {
            t = t.replacen(&format!("Tarefa {antigo:03} — "), &format!("Tarefa {numero:03} — "), 1);
        }
        t
    };
    let destino = |c: &str| movidas.iter().find(|(de, _)| de == c).map(|(_, para)| para.clone()).unwrap_or_else(|| c.to_string());
    for p in &paginas {
        let onde = destino(&p.path);
        let Ok(texto) = handle_read_page(vault_path.clone(), onde.clone()) else { continue };
        let nova = reescrever(&onde, &texto);
        if nova != texto {
            handle_write_page(vault_path.clone(), onde.clone(), nova)?;
            if !movidas.iter().any(|(_, para)| para == &onde) {
                feito.paginas_atualizadas += 1;
            }
        }
    }

    // `depende:` por número.
    for outra in handle_tarefas_do_projeto(vault_path.clone(), slug.clone())? {
        let cita = |d: &String| d.trim().trim_start_matches("[[").trim_end_matches("]]").trim().parse::<u32>() == Ok(antigo);
        if outra.caminho == novo || !outra.depende.iter().any(cita) {
            continue;
        }
        if !gemeas.is_empty() {
            feito.avisos.push(format!(
                "{:03} depende de {antigo:03}, que continua sendo de {}: confira se era desta",
                outra.numero,
                gemeas.join(", ")
            ));
            continue;
        }
        let deps: Vec<String> = outra.depende.iter().map(|d| if cita(d) { numero.to_string() } else { d.clone() }).collect();
        let texto = handle_read_page(vault_path.clone(), outra.caminho.clone())?;
        handle_write_page(vault_path.clone(), outra.caminho.clone(), projeto::com_dependencias(&texto, &outra.caminho, &deps)?)?;
        feito.paginas_atualizadas += 1;
    }

    // A fila de propostas acompanha: senão aplicar uma delas recriaria a
    // tarefa no nome antigo.
    propor::mudar_de_lugar(&vault_path, &destino, &reescrever)?;
    Ok(feito)
}

/// Propõe a troca de número: o caminho do agente, que não grava.
pub fn handle_propor_renumeracao(
    vault_path: String,
    caminho: String,
    numero: Option<u32>,
    motivo: String,
    autor: String,
    quando: String,
    lote: Option<String>,
) -> Result<String, String> {
    // Pedir de novo troca o pedido anterior, em vez de enfileirar dois.
    for p in crate::handle_listar_propostas(vault_path.clone())? {
        if p.operacao == Operacao::Mover && p.origem.as_deref() == Some(caminho.as_str()) {
            propor::apagar(&vault_path, &p.id);
        }
    }
    let (tarefa, numero, novo) = conferir(&vault_path, &caminho, numero)?;
    let pasta = projeto::pasta_das_tarefas(&tarefa.projeto);
    let ocupado_na_fila = nomes_ocupados(&vault_path, &pasta).iter().any(|n| projeto::numero_do_caminho(n) == Some(numero));
    if ocupado_na_fila {
        return Err(format!("o número {numero:03} já está pedido por outra proposta"));
    }
    let conteudo = handle_read_page(vault_path.clone(), caminho.clone())?;
    let motivo = if motivo.trim().is_empty() { format!("tarefa {:03} vira {numero:03}", tarefa.numero) } else { motivo };
    let p = Proposta {
        operacao: Operacao::Mover,
        origem: Some(caminho),
        ..proposta_nova(&vault_path, &autor, novo, conteudo, motivo, quando, lote)
    };
    crate::handle_propor(vault_path, p)
}

#[cfg(test)]
mod testes {
    use super::*;
    use anotadinho_core::projeto::montar_tarefa;

    const PASTA: &str = "pages/projetos/saas/tarefas";

    fn gravar(v: &str, caminho: &str, texto: &str) {
        handle_write_page(v.into(), caminho.into(), texto.into()).unwrap();
    }

    fn ler(v: &str, caminho: &str) -> String {
        handle_read_page(v.into(), caminho.into()).unwrap()
    }

    fn vault() -> (tempfile::TempDir, String) {
        let dir = tempfile::TempDir::new().unwrap();
        let v = dir.path().to_string_lossy().to_string();
        for (caminho, texto) in projeto::montar_projeto("saas", "SaaS", "2026-11-30") {
            gravar(&v, &caminho, &texto);
        }
        for (n, titulo) in [(1, "login"), (1, "login social"), (2, "painel")] {
            gravar(&v, &projeto::caminho_da_tarefa("saas", n, titulo), &montar_tarefa("saas", titulo, "", "2026-11-30"));
        }
        (dir, v)
    }

    fn conversa(v: &str, numero: u32, dona: &str) -> String {
        let c = projeto::caminho_da_conversa_da_tarefa("saas", numero);
        gravar(v, &c, &format!("---\ntitle: Tarefa {numero:03} — x\ntarefa: {dona}\ncontexto:\n- {dona}\n---\n\noi\n"));
        c
    }

    #[test]
    fn trocar_inteiro_nao_pega_prefixo() {
        assert_eq!(trocar_inteiro("[[001-login]] 001-login-social x001-login", "001-login", "009-login"), "[[009-login]] 001-login-social x001-login");
    }

    #[test]
    fn a_gemea_ganha_o_proximo_numero_e_leva_so_o_que_e_dela() {
        let (_g, v) = vault();
        let (a, b) = (format!("{PASTA}/001-login.md"), format!("{PASTA}/001-login-social.md"));
        let c = conversa(&v, 1, &b);
        gravar(&v, "pages/nota.md", "ver [[001-login-social]] e [[001-login]]\n");
        let r = handle_renumerar_tarefa(v.clone(), b.clone(), None).unwrap();
        assert_eq!((r.numero, r.caminho.as_str()), (3, format!("{PASTA}/003-login-social.md").as_str()));
        assert!(!Path::new(&v).join(&b).exists() && Path::new(&v).join(&a).exists());
        assert_eq!(ler(&v, "pages/nota.md"), "ver [[003-login-social]] e [[001-login]]\n");
        let nova = ler(&v, &projeto::caminho_da_conversa_da_tarefa("saas", 3));
        assert!(nova.contains("Tarefa 003 — x") && nova.contains(&format!("tarefa: {}", r.caminho)), "{nova}");
        assert!(!Path::new(&v).join(c).exists());
    }

    #[test]
    fn a_conversa_da_outra_fica_e_o_depende_ambiguo_avisa() {
        let (_g, v) = vault();
        let c = conversa(&v, 1, &format!("{PASTA}/001-login.md"));
        let painel = format!("{PASTA}/002-painel.md");
        let com = projeto::com_dependencias(&ler(&v, &painel), &painel, &["1".into()]).unwrap();
        gravar(&v, &painel, &com);
        let r = handle_renumerar_tarefa(v.clone(), format!("{PASTA}/001-login-social.md"), Some(7)).unwrap();
        assert!(Path::new(&v).join(c).exists(), "a conversa é da que ficou");
        assert!(r.avisos.iter().any(|a| a.contains("depende de 001")), "{:?}", r.avisos);
        // Sem gêmea, o `depende:` acompanha.
        let r = handle_renumerar_tarefa(v.clone(), format!("{PASTA}/001-login.md"), Some(9)).unwrap();
        assert!(r.avisos.is_empty(), "{:?}", r.avisos);
        assert_eq!(Tarefa::ler(&painel, &ler(&v, &painel)).unwrap().depende, ["9"]);
    }

    #[test]
    fn recusa_numero_ocupado_zero_e_o_proprio() {
        let (_g, v) = vault();
        let painel = format!("{PASTA}/002-painel.md");
        let erro = handle_renumerar_tarefa(v.clone(), painel.clone(), Some(1)).unwrap_err();
        assert!(erro.contains("já é de 001-login"), "{erro}");
        assert!(handle_renumerar_tarefa(v.clone(), painel.clone(), Some(0)).is_err());
        assert!(handle_renumerar_tarefa(v, painel, Some(2)).is_err());
    }

    #[test]
    fn o_agente_propoe_e_aplicar_faz_a_troca_inteira_sem_perder_edicao() {
        let (_g, v) = vault();
        let a = format!("{PASTA}/001-login.md");
        let b = format!("{PASTA}/001-login-social.md");
        let propor_um = |c: &str, n: Option<u32>| {
            handle_propor_renumeracao(v.clone(), c.into(), n, String::new(), "mcp".into(), "2026-11-30 10:00".into(), Some("numeros".into()))
        };
        propor_um(&a, None).unwrap();
        propor_um(&b, None).unwrap();
        // Pedir de novo troca, não duplica; e número já pedido é recusado.
        propor_um(&b, Some(8)).unwrap();
        assert!(propor_um(&format!("{PASTA}/002-painel.md"), Some(8)).is_err());
        assert!(Path::new(&v).join(&a).exists(), "propor não grava");
        assert_eq!(crate::handle_listar_propostas(v.clone()).unwrap().len(), 2);
        // A pessoa edita a tarefa depois do pedido.
        gravar(&v, &a, &format!("{}\nminha nota\n", ler(&v, &a)));
        let c = conversa(&v, 1, &a);
        let gravados = crate::handle_aplicar_lote(v.clone(), "numeros".into()).unwrap();
        assert_eq!(gravados.len(), 2);
        assert!(ler(&v, &format!("{PASTA}/003-login.md")).contains("minha nota"));
        assert!(Path::new(&v).join(format!("{PASTA}/008-login-social.md")).exists());
        assert!(!Path::new(&v).join(c).exists(), "a conversa foi junto");
    }

    #[test]
    fn a_proposta_pendente_acompanha_a_tarefa() {
        let (_g, v) = vault();
        let painel = format!("{PASTA}/002-painel.md");
        let troca = anotadinho_core::mescla::Troca { antigo: String::new(), novo: "do agente\n".into() };
        crate::handle_propor_trechos(v.clone(), painel.clone(), vec![troca], String::new(), "t".into(), "2026-11-30 10:00".into(), None).unwrap();
        let r = handle_renumerar_tarefa(v.clone(), painel, Some(5)).unwrap();
        let p = crate::handle_listar_propostas(v.clone()).unwrap().remove(0);
        assert_eq!(p.alvo, r.caminho);
        crate::handle_aplicar_proposta(v.clone(), p.id).unwrap();
        assert!(ler(&v, &r.caminho).contains("do agente"));
    }
}
