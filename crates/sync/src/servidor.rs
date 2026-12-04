//! O lado que atende: escuta numa porta TCP e responde a quem estiver
//! pareado (ou a quem souber o código de um convite aberto).

use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;

use crate::canal::{Canal, Gravacao, Ola, Pedido, Resposta, Retorno, VERSAO};
use crate::cripto;
use crate::estado::{Estado, Par};
use anotadinho_core::sincronia::caminho_aceitavel;

/// A porta de sempre. Ocupada (outro Anotadinho na mesma máquina), vale
/// qualquer uma: o anúncio diz qual.
pub const PORTA: u16 = 47391;

/// Quanto um lote de leitura pode pesar antes de o resto ir na próxima volta.
const LOTE: usize = 24 * 1024 * 1024;

const VALIDADE_DO_CONVITE: Duration = Duration::from_secs(600);
const TENTATIVAS: u32 = 3;

struct Convite {
    codigo: String,
    ate: Instant,
    erros: u32,
}

pub(crate) fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}

pub(crate) fn de_b64(s: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD.decode(s).map_err(|_| "base64 inválido".to_string())
}

/// O servidor rodando. Para ao sair de escopo.
pub struct Servidor {
    pub porta: u16,
    parar: Arc<AtomicBool>,
    convite: Arc<Mutex<Option<Convite>>>,
    /// Quantas sincronizações vindas de fora terminaram: quem mostra a tela
    /// sabe que precisa reler.
    pub atendidas: Arc<std::sync::atomic::AtomicU64>,
}

impl Servidor {
    pub fn iniciar(raiz: PathBuf, porta: u16) -> Result<Self, String> {
        let ouvinte = TcpListener::bind(("0.0.0.0", porta))
            .or_else(|_| TcpListener::bind(("0.0.0.0", 0)))
            .map_err(|e| format!("não consegui abrir uma porta pra sincronizar: {e}"))?;
        let porta = ouvinte.local_addr().map_err(|e| e.to_string())?.port();
        ouvinte.set_nonblocking(true).map_err(|e| e.to_string())?;
        let parar = Arc::new(AtomicBool::new(false));
        let convite: Arc<Mutex<Option<Convite>>> = Arc::new(Mutex::new(None));
        let atendidas = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let (p, c, a) = (parar.clone(), convite.clone(), atendidas.clone());
        std::thread::spawn(move || {
            while !p.load(Ordering::Relaxed) {
                match ouvinte.accept() {
                    Ok((s, _)) => {
                        let (raiz, c, a) = (raiz.clone(), c.clone(), a.clone());
                        std::thread::spawn(move || {
                            let _ = s.set_nonblocking(false);
                            if let Ok(true) = atender(&raiz, s, &c) {
                                a.fetch_add(1, Ordering::Relaxed);
                            }
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        });
        Ok(Self { porta, parar, convite, atendidas })
    }

    /// Abre um convite: quem digitar este código em até 10 minutos pareia.
    pub fn convidar(&self) -> String {
        let codigo = cripto::codigo_novo();
        *self.convite.lock().unwrap() = Some(Convite { codigo: codigo.clone(), ate: Instant::now() + VALIDADE_DO_CONVITE, erros: 0 });
        codigo
    }

    pub fn cancelar_convite(&self) {
        *self.convite.lock().unwrap() = None;
    }

    /// O convite aberto e quantos segundos ainda vale.
    pub fn convite(&self) -> Option<(String, u64)> {
        let g = self.convite.lock().unwrap();
        g.as_ref().filter(|c| c.ate > Instant::now()).map(|c| (c.codigo.clone(), (c.ate - Instant::now()).as_secs()))
    }

    pub fn parar(&self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}

impl Drop for Servidor {
    fn drop(&mut self) {
        self.parar();
    }
}

fn endereco_de(par: Option<SocketAddr>, porta: u16) -> Option<String> {
    par.filter(|_| porta != 0).map(|a| SocketAddr::new(a.ip(), porta).to_string())
}

/// Uma conexão do começo ao fim. `Ok(true)` se uma sincronização terminou.
fn atender(raiz: &std::path::Path, s: TcpStream, convite: &Mutex<Option<Convite>>) -> Result<bool, String> {
    let estado = Estado::do_vault(raiz);
    let eu = estado.dispositivo()?;
    let mut canal = Canal::novo(s, false);
    let recusar = |canal: &mut Canal, motivo: String| {
        let _ = canal.enviar(&Resposta::Recusado(motivo.clone()));
        Err(motivo)
    };
    match canal.receber::<Ola>()? {
        Ola::Sincronizar { versao, id, nome, porta, nonce } => {
            if versao != VERSAO {
                return recusar(&mut canal, format!("versões diferentes do protocolo ({versao} e {VERSAO}): atualize as duas máquinas"));
            }
            if id == eu.id {
                return recusar(&mut canal, "é esta mesma cópia do vault".into());
            }
            let Some(par) = estado.pares().into_iter().find(|p| p.id == id) else {
                return recusar(&mut canal, format!("{} não está pareada com \"{nome}\": pareie de novo", eu.nome));
            };
            let _trava = match estado.travar() {
                Ok(t) => t,
                Err(e) => return recusar(&mut canal, e),
            };
            let meu_nonce = cripto::aleatorio::<32>();
            canal.enviar(&Resposta::Aceito { id: eu.id.clone(), nome: eu.nome.clone(), nonce: cripto::hex(&meu_nonce) })?;
            let chaves = cripto::derivar(&par.segredo_bytes(), nonce.as_bytes(), &cripto::hex(&meu_nonce).into_bytes(), false);
            let prova: String = canal.receber()?;
            if !chaves.conferir(&de_b64(&prova)?) {
                return Err(format!("{nome} não provou o segredo do par"));
            }
            canal.enviar(&b64(&chaves.prova()))?;
            canal.cifrar(chaves);
            let endereco = endereco_de(canal.par(), porta);
            estado.atualizar_par(&par.id, |p| {
                p.nome = nome;
                if endereco.is_some() {
                    p.endereco = endereco;
                }
            })?;
            servir(&estado, &par, &mut canal)
        }
        Ola::Parear { versao, id, nome, porta, msg } => {
            if versao != VERSAO {
                return recusar(&mut canal, format!("versões diferentes do protocolo ({versao} e {VERSAO}): atualize as duas máquinas"));
            }
            let codigo = {
                let g = convite.lock().unwrap();
                match g.as_ref() {
                    Some(c) if c.ate > Instant::now() && c.erros < TENTATIVAS => cripto::normalizar_codigo(&c.codigo),
                    _ => return recusar(&mut canal, format!("{} não tem convite aberto: gere um código lá primeiro", eu.nome)),
                }
            };
            let (st, minha) = spake2::Spake2::<spake2::Ed25519Group>::start_symmetric(
                &spake2::Password::new(codigo.as_bytes()),
                &spake2::Identity::new(b"anotadinho-sync-1"),
            );
            canal.enviar(&Resposta::ParearAceito { id: eu.id.clone(), nome: eu.nome.clone(), msg: b64(&minha) })?;
            let dele = de_b64(&msg)?;
            let chave = st.finish(&dele).map_err(|_| "pareamento inválido".to_string())?;
            let chaves = cripto::derivar(&chave, cripto::hash(&dele).as_bytes(), cripto::hash(&minha).as_bytes(), false);
            let prova: String = canal.receber()?;
            if !chaves.conferir(&de_b64(&prova)?) {
                // Cada erro gasta uma tentativa: três chutes e o convite morre.
                if let Some(c) = convite.lock().unwrap().as_mut() {
                    c.erros += 1;
                }
                return Err("código de pareamento errado".into());
            }
            canal.enviar(&b64(&chaves.prova()))?;
            canal.cifrar(chaves);
            let segredo = cripto::aleatorio::<32>();
            canal.enviar(&Pedido::Segredo(b64(&segredo)))?;
            match canal.receber::<Retorno>()? {
                Retorno::Ok => {}
                _ => return Err("o outro lado não confirmou o pareamento".into()),
            }
            estado.guardar_par(Par { id, nome, segredo: b64(&segredo), endereco: endereco_de(canal.par(), porta), ultima: None })?;
            *convite.lock().unwrap() = None;
            // Só agora o outro lado pode dar o pareamento por feito: antes,
            // uma sincronização logo em seguida achava o par ainda não gravado.
            canal.enviar(&Retorno::Ok)?;
            Ok(false)
        }
    }
}

fn servir(estado: &Estado, par: &Par, canal: &mut Canal) -> Result<bool, String> {
    let raiz = estado.raiz().to_path_buf();
    loop {
        let r = match canal.receber::<Pedido>()? {
            Pedido::Manifesto => Retorno::Manifesto { arquivos: crate::disco::varrer(&raiz)?, base: estado.base(&par.id) },
            Pedido::Ler(caminhos) => {
                let mut fora = Vec::new();
                let mut peso = 0;
                for c in caminhos {
                    if !caminho_aceitavel(&c) {
                        continue;
                    }
                    // O que passou do lote fica pra próxima volta; um arquivo
                    // sozinho maior que o lote ainda vai.
                    if peso > LOTE {
                        break;
                    }
                    if let Ok(b) = std::fs::read(raiz.join(&c)) {
                        peso += b.len();
                        fora.push((c, b64(&b)));
                    }
                }
                Retorno::Arquivos(fora)
            }
            Pedido::Aplicar { gravar, apagar } => Retorno::Aplicado { recusados: aplicar(&raiz, gravar, apagar) },
            Pedido::Concluir { base, quando } => {
                estado.gravar_base(&par.id, &base)?;
                estado.guardar_textos(&base);
                estado.atualizar_par(&par.id, |p| p.ultima = Some(quando))?;
                canal.enviar(&Retorno::Ok)?;
                return Ok(true);
            }
            Pedido::Tchau => return Ok(false),
            Pedido::Segredo(_) => Retorno::Erro("pedido fora de lugar".into()),
        };
        canal.enviar(&r)?;
    }
}

/// Escreve e apaga o que o outro lado mandou, conferindo antes que o disco
/// ainda é o que ele achava. Devolve o que ficou de fora.
pub fn aplicar(raiz: &std::path::Path, gravar: Vec<Gravacao>, apagar: Vec<(String, String)>) -> Vec<String> {
    let mut recusados = Vec::new();
    for g in gravar {
        let ok = caminho_aceitavel(&g.caminho)
            && crate::disco::hash_atual(raiz, &g.caminho) == g.antes
            && de_b64(&g.conteudo).and_then(|b| crate::disco::escrever(raiz, &g.caminho, &b)).is_ok();
        if !ok {
            recusados.push(g.caminho);
        }
    }
    for (c, hash) in apagar {
        let ok = caminho_aceitavel(&c)
            && crate::disco::hash_atual(raiz, &c).as_deref() == Some(hash.as_str())
            && crate::disco::apagar(raiz, &c).is_ok();
        if !ok {
            recusados.push(c);
        }
    }
    recusados
}
