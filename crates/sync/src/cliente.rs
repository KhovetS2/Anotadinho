//! O lado que chama: pareia com um código, e sincroniza com um par.
//!
//! Quem chama decide tudo: lê os dois manifestos, planeja, mescla e manda
//! o servidor aplicar a parte dele. O servidor só confere e obedece — duas
//! cabeças decidindo o mesmo arquivo era como as escritas se cruzavam.

use std::collections::BTreeSet;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

use anotadinho_core::mescla::{mesclar, mesclar_lados};
use anotadinho_core::proposta::{self, Operacao, Proposta};
use anotadinho_core::sincronia::{self, Acao, Juncao, Manifesto};
use serde::{Deserialize, Serialize};

use crate::canal::{Canal, Gravacao, Ola, Pedido, Resposta, Retorno, VERSAO};
use crate::cripto;
use crate::estado::{Estado, Par};
use crate::servidor::{b64, de_b64};

/// O que uma sincronização fez.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relatorio {
    pub par: String,
    pub recebidos: Vec<String>,
    pub enviados: Vec<String>,
    pub apagados_aqui: Vec<String>,
    pub apagados_la: Vec<String>,
    pub mesclados: Vec<String>,
    /// Notas em que as duas máquinas mudaram o mesmo trecho: a decisão
    /// foi pra fila de propostas (ciclo 546).
    #[serde(default)]
    pub propostas: Vec<String>,
    /// As cópias "(conflito de …)" criadas — só o que não dá pra comparar
    /// por linha (binário, texto ilegível).
    pub conflitos: Vec<String>,
    /// Mudaram no meio da sincronização: ficam pra próxima.
    pub adiados: Vec<String>,
}

impl Relatorio {
    pub fn nada(&self) -> bool {
        self.recebidos.is_empty()
            && self.enviados.is_empty()
            && self.apagados_aqui.is_empty()
            && self.apagados_la.is_empty()
            && self.mesclados.is_empty()
            && self.propostas.is_empty()
            && self.conflitos.is_empty()
    }

    /// Uma linha, pra aviso.
    pub fn resumo(&self) -> String {
        if self.nada() && self.adiados.is_empty() {
            return format!("{}: já estava igual", self.par);
        }
        let mut partes = Vec::new();
        for (n, rotulo) in [
            (self.recebidos.len(), "recebido(s)"),
            (self.enviados.len(), "enviado(s)"),
            (self.apagados_aqui.len() + self.apagados_la.len(), "apagado(s)"),
            (self.mesclados.len(), "mesclado(s)"),
            (self.propostas.len(), "pra revisar"),
            (self.conflitos.len(), "conflito(s)"),
            (self.adiados.len(), "adiado(s)"),
        ] {
            if n > 0 {
                partes.push(format!("{n} {rotulo}"));
            }
        }
        format!("{}: {}", self.par, partes.join(", "))
    }
}

fn conectar(endereco: &str) -> Result<TcpStream, String> {
    let alvo = endereco
        .to_socket_addrs()
        .map_err(|e| format!("endereço {endereco}: {e}"))?
        .next()
        .ok_or_else(|| format!("endereço {endereco} não resolve"))?;
    TcpStream::connect_timeout(&alvo, Duration::from_secs(5)).map_err(|e| format!("não alcancei {endereco}: {e}"))
}

/// Pareia com quem abriu um convite: devolve o par já guardado.
///
/// `porta` é onde este lado atende (0 se não atende): o outro guarda pra
/// conseguir chamar de volta.
pub fn parear(raiz: &Path, endereco: &str, codigo: &str, porta: u16) -> Result<Par, String> {
    let estado = Estado::do_vault(raiz);
    let eu = estado.dispositivo()?;
    let codigo = cripto::normalizar_codigo(codigo);
    if codigo.len() != 10 {
        return Err("o código tem 10 letras e números (ex.: 7KQ2M-X9PRT)".into());
    }
    let mut canal = Canal::novo(conectar(endereco)?, true);
    let (st, minha) = spake2::Spake2::<spake2::Ed25519Group>::start_symmetric(
        &spake2::Password::new(codigo.as_bytes()),
        &spake2::Identity::new(b"anotadinho-sync-1"),
    );
    canal.enviar(&Ola::Parear { versao: VERSAO, id: eu.id.clone(), nome: eu.nome.clone(), porta, msg: b64(&minha) })?;
    let (id, nome, dele) = match canal.receber::<Resposta>()? {
        Resposta::ParearAceito { id, nome, msg } => (id, nome, de_b64(&msg)?),
        Resposta::Recusado(m) => return Err(m),
        Resposta::Aceito { .. } => return Err("resposta fora de lugar".into()),
    };
    if id == eu.id {
        return Err("é esta mesma cópia do vault".into());
    }
    let chave = st.finish(&dele).map_err(|_| "pareamento inválido".to_string())?;
    let chaves = cripto::derivar(&chave, cripto::hash(&minha).as_bytes(), cripto::hash(&dele).as_bytes(), true);
    canal.enviar(&b64(&chaves.prova()))?;
    // Código errado: o outro lado só fecha, sem dizer nada que ajude a chutar.
    let prova: String = canal.receber().map_err(|_| "código errado ou vencido".to_string())?;
    if !chaves.conferir(&de_b64(&prova)?) {
        return Err("a outra máquina não provou o código".into());
    }
    canal.cifrar(chaves);
    let segredo = match canal.receber::<Pedido>()? {
        Pedido::Segredo(s) => s,
        _ => return Err("o outro lado não mandou o segredo do par".into()),
    };
    let par = Par { id, nome, segredo, endereco: Some(endereco.to_string()), ultima: None };
    estado.guardar_par(par.clone())?;
    canal.enviar(&Retorno::Ok)?;
    match canal.receber::<Retorno>()? {
        Retorno::Ok => Ok(par),
        _ => Err("a outra máquina não confirmou o pareamento".into()),
    }
}

struct Sessao {
    canal: Canal,
}

impl Sessao {
    fn pedir(&mut self, p: &Pedido) -> Result<Retorno, String> {
        self.canal.enviar(p)?;
        match self.canal.receber::<Retorno>()? {
            Retorno::Erro(e) => Err(e),
            r => Ok(r),
        }
    }

    fn manifesto(&mut self) -> Result<(Manifesto, Manifesto), String> {
        match self.pedir(&Pedido::Manifesto)? {
            Retorno::Manifesto { arquivos, base } => Ok((arquivos, base)),
            _ => Err("resposta fora de lugar".into()),
        }
    }

    /// Lê arquivos do outro lado, em quantas voltas o tamanho pedir.
    fn ler(&mut self, caminhos: &[String]) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
        let mut fora = std::collections::BTreeMap::new();
        let mut faltam: Vec<String> = caminhos.to_vec();
        while !faltam.is_empty() {
            let Retorno::Arquivos(lote) = self.pedir(&Pedido::Ler(faltam.clone()))? else {
                return Err("resposta fora de lugar".into());
            };
            if lote.is_empty() {
                // Sumiu de lá entre o manifesto e a leitura.
                break;
            }
            for (c, b) in lote {
                fora.insert(c, de_b64(&b)?);
            }
            faltam.retain(|c| !fora.contains_key(c));
        }
        Ok(fora)
    }

    fn aplicar(&mut self, gravar: Vec<Gravacao>, apagar: Vec<(String, String)>) -> Result<Vec<String>, String> {
        let mut recusados = Vec::new();
        let mut lote = Vec::new();
        let mut peso = 0;
        let mut mandar = |s: &mut Self, lote: &mut Vec<Gravacao>, apagar: Vec<(String, String)>| -> Result<(), String> {
            let Retorno::Aplicado { recusados: r } = s.pedir(&Pedido::Aplicar { gravar: std::mem::take(lote), apagar })? else {
                return Err("resposta fora de lugar".into());
            };
            recusados.extend(r);
            Ok(())
        };
        for g in gravar {
            peso += g.conteudo.len();
            lote.push(g);
            if peso > 16 * 1024 * 1024 {
                mandar(self, &mut lote, Vec::new())?;
                peso = 0;
            }
        }
        mandar(self, &mut lote, apagar)?;
        Ok(recusados)
    }
}

fn abrir(estado: &Estado, par: &Par, endereco: &str, porta: u16) -> Result<Sessao, String> {
    let eu = estado.dispositivo()?;
    let mut canal = Canal::novo(conectar(endereco)?, true);
    let meu = cripto::hex(&cripto::aleatorio::<32>());
    canal.enviar(&Ola::Sincronizar { versao: VERSAO, id: eu.id.clone(), nome: eu.nome.clone(), porta, nonce: meu.clone() })?;
    let (id, nonce) = match canal.receber::<Resposta>()? {
        Resposta::Aceito { id, nonce, .. } => (id, nonce),
        Resposta::Recusado(m) => return Err(m),
        Resposta::ParearAceito { .. } => return Err("resposta fora de lugar".into()),
    };
    // Outra máquina atendendo no endereço antigo do par.
    if id != par.id {
        return Err(format!("quem atendeu em {endereco} não é {}", par.nome));
    }
    let chaves = cripto::derivar(&par.segredo_bytes(), meu.as_bytes(), nonce.as_bytes(), true);
    canal.enviar(&b64(&chaves.prova()))?;
    let prova: String = canal.receber().map_err(|_| format!("{} recusou o segredo: pareie de novo", par.nome))?;
    if !chaves.conferir(&de_b64(&prova)?) {
        return Err(format!("{} não provou o segredo do par", par.nome));
    }
    canal.cifrar(chaves);
    Ok(Sessao { canal })
}

/// Sincroniza este vault com um par. `quando` é `AAAA-MM-DD HH:MM`: a data
/// vai no nome das cópias de conflito.
pub fn sincronizar(raiz: &Path, par_id: &str, endereco: Option<&str>, porta: u16, quando: &str) -> Result<Relatorio, String> {
    let estado = Estado::do_vault(raiz);
    let par = estado
        .pares()
        .into_iter()
        .find(|p| p.id == par_id || p.nome == par_id)
        .ok_or_else(|| format!("nenhum par chamado {par_id}"))?;
    let endereco = endereco
        .map(str::to_string)
        .or_else(|| par.endereco.clone())
        .ok_or_else(|| format!("não sei onde {} está: informe o endereço", par.nome))?;
    let _trava = estado.travar()?;
    let mut s = abrir(&estado, &par, &endereco, porta)?;
    let r = sessao(&estado, &par, &mut s, quando);
    let _ = s.canal.enviar(&Pedido::Tchau);
    let r = r?;
    estado.atualizar_par(&par.id, |p| {
        p.endereco = Some(endereco);
        p.ultima = Some(quando.to_string());
    })?;
    Ok(r)
}

fn sessao(estado: &Estado, par: &Par, s: &mut Sessao, quando: &str) -> Result<Relatorio, String> {
    let raiz = estado.raiz();
    let (remoto, base_dele) = s.manifesto()?;
    let local = crate::disco::varrer(raiz)?;
    let base = sincronia::base_comum(&estado.base(&par.id), &base_dele);
    let plano = sincronia::planejar(&local, &remoto, &base);
    sincronia::conferir_apagamentos(&plano, &base)?;

    let eu = estado.dispositivo()?;
    let mut rel = Relatorio { par: par.nome.clone(), ..Default::default() };
    let precisa: Vec<String> = plano
        .acoes
        .iter()
        .filter(|(_, a)| matches!(a, Acao::Puxar | Acao::Divergiu))
        .map(|(c, _)| c.clone())
        .collect();
    let de_la = s.ler(&precisa)?;
    let mut gravar: Vec<Gravacao> = Vec::new();
    let mut apagar: Vec<(String, String)> = Vec::new();
    let mut ocupados: BTreeSet<String> = local.keys().chain(remoto.keys()).cloned().collect();
    let data = quando.split_whitespace().next().unwrap_or(quando);

    // Escreve aqui só se o disco ainda é o que foi lido no começo.
    let escrever_aqui = |rel: &mut Relatorio, c: &str, b: &[u8], antes: Option<&String>| -> bool {
        if crate::disco::hash_atual(raiz, c).as_ref() != antes {
            rel.adiados.push(c.to_string());
            return false;
        }
        match crate::disco::escrever(raiz, c, b) {
            Ok(()) => true,
            Err(_) => {
                rel.adiados.push(c.to_string());
                false
            }
        }
    };
    let ler_aqui = |c: &str| std::fs::read(raiz.join(c));

    for (c, acao) in &plano.acoes {
        let (l, r) = (local.get(c), remoto.get(c));
        match acao {
            Acao::Puxar => {
                let Some(b) = de_la.get(c) else { continue };
                if escrever_aqui(&mut rel, c, b, l) {
                    rel.recebidos.push(c.clone());
                }
            }
            Acao::Empurrar => {
                let Ok(b) = ler_aqui(c) else { continue };
                gravar.push(Gravacao { caminho: c.clone(), conteudo: b64(&b), antes: r.cloned() });
                rel.enviados.push(c.clone());
            }
            Acao::ApagarLocal => {
                if crate::disco::hash_atual(raiz, c).as_ref() == l && crate::disco::apagar(raiz, c).is_ok() {
                    rel.apagados_aqui.push(c.clone());
                } else {
                    rel.adiados.push(c.clone());
                }
            }
            Acao::ApagarRemoto => {
                if let Some(h) = r {
                    apagar.push((c.clone(), h.clone()));
                    rel.apagados_la.push(c.clone());
                }
            }
            Acao::Divergiu => {
                let (Ok(meu), Some(dele)) = (ler_aqui(c), de_la.get(c)) else { continue };
                let comum = || base.get(c).and_then(|h| estado.objeto(h)).unwrap_or_default();
                let decisao = match sincronia::juncao(c) {
                    Juncao::Texto => match (String::from_utf8(comum()), std::str::from_utf8(&meu), std::str::from_utf8(dele)) {
                        (Ok(b), Ok(m), Ok(d)) => match mesclar(&b, m, d) {
                            Some(j) => Decisao::Junta(j),
                            None => {
                                let (aqui, la) = mesclar_lados(&b, m, d);
                                Decisao::Revisar { aqui, la }
                            }
                        },
                        _ => Decisao::Copia,
                    },
                    Juncao::Linhas => match (std::str::from_utf8(&meu), std::str::from_utf8(dele)) {
                        (Ok(m), Ok(d)) => Decisao::Junta(sincronia::unir_linhas(m, d)),
                        _ => Decisao::Copia,
                    },
                    Juncao::Nenhuma => Decisao::Copia,
                };
                match decisao {
                    Decisao::Junta(j) => {
                        if escrever_aqui(&mut rel, c, j.as_bytes(), l) {
                            gravar.push(Gravacao { caminho: c.clone(), conteudo: b64(j.as_bytes()), antes: r.cloned() });
                            rel.mesclados.push(c.clone());
                        }
                    }
                    Decisao::Revisar { aqui, la } => {
                        // A página fica com a versão daqui só no que brigou; a
                        // de lá vira proposta, revisável trecho a trecho. Ela
                        // vai pras duas máquinas: decide-se em qualquer uma, e
                        // aplicar ou recusar viaja na próxima sincronização.
                        if !escrever_aqui(&mut rel, c, aqui.as_bytes(), l) {
                            continue;
                        }
                        gravar.push(Gravacao { caminho: c.clone(), conteudo: b64(aqui.as_bytes()), antes: r.cloned() });
                        let p = proposta_de_conflito(c, &la, &eu.nome, &par.nome, quando, |id| {
                            ocupados.contains(&proposta::arquivo(id, "json"))
                        });
                        for (caminho, bytes) in [
                            (proposta::arquivo(&p.id, "json"), serde_json::to_vec_pretty(&p).map_err(|e| e.to_string())?),
                            (proposta::arquivo(&p.id, "base"), aqui.into_bytes()),
                        ] {
                            ocupados.insert(caminho.clone());
                            if crate::disco::escrever(raiz, &caminho, &bytes).is_ok() {
                                gravar.push(Gravacao { caminho, conteudo: b64(&bytes), antes: None });
                            }
                        }
                        rel.propostas.push(c.clone());
                    }
                    Decisao::Copia => {
                        // A daqui fica no lugar nos dois lados; a de lá, ao lado.
                        let copia = sincronia::nome_de_conflito(c, &par.nome, data, |x| ocupados.contains(x));
                        ocupados.insert(copia.clone());
                        if escrever_aqui(&mut rel, &copia, dele, None) {
                            gravar.push(Gravacao { caminho: copia.clone(), conteudo: b64(dele), antes: None });
                            gravar.push(Gravacao { caminho: c.clone(), conteudo: b64(&meu), antes: r.cloned() });
                            rel.conflitos.push(copia);
                        }
                    }
                }
            }
        }
    }

    let recusados = s.aplicar(gravar, apagar)?;
    for c in &recusados {
        rel.enviados.retain(|x| x != c);
        rel.apagados_la.retain(|x| x != c);
        rel.adiados.push(c.clone());
    }

    // A base nova é o que ficou igual dos dois lados — inclusive o que
    // ninguém mexeu. O adiado fica de fora e é decidido na próxima.
    let (remoto_novo, _) = s.manifesto()?;
    let local_novo = crate::disco::varrer(raiz)?;
    let base_nova = sincronia::base_comum(&local_novo, &remoto_novo);
    match s.pedir(&Pedido::Concluir { base: base_nova.clone(), quando: quando.to_string() })? {
        Retorno::Ok => {}
        _ => return Err("o outro lado não confirmou o fim".into()),
    }
    estado.gravar_base(&par.id, &base_nova)?;
    estado.guardar_textos(&base_nova);
    rel.adiados.sort();
    rel.adiados.dedup();
    Ok(rel)
}

/// O que fazer com um arquivo que as duas máquinas mudaram.
enum Decisao {
    Junta(String),
    /// `aqui` vai pro lugar; `la`, pra fila de propostas.
    Revisar { aqui: String, la: String },
    Copia,
}

/// A proposta que leva a versão da outra máquina. O id não pode bater com
/// nenhum arquivo dos dois lados: as duas filas viram uma.
fn proposta_de_conflito(alvo: &str, la: &str, eu: &str, dele: &str, quando: &str, ocupado: impl Fn(&str) -> bool) -> Proposta {
    let raiz = format!("{}-sync-{}", anotadinho_core::fluxo::slug_de_titulo(alvo), quando.replace(['-', ' ', ':'], ""));
    let id = std::iter::once(raiz.clone())
        .chain((2..).map(|n| format!("{raiz}-{n}")))
        .find(|id| !ocupado(id))
        .unwrap_or(raiz);
    Proposta {
        id,
        autor: format!("sincronização · {dele}"),
        quando: quando.to_string(),
        motivo: format!(
            "{eu} e {dele} mudaram o mesmo trecho desta nota. A página ficou com a versão de {eu}; aprove os trechos de {dele} que quiser manter."
        ),
        alvo: alvo.to_string(),
        operacao: Operacao::Substituir,
        conteudo: la.to_string(),
        origem: None,
        revisao: None,
        lote: None,
    }
}
