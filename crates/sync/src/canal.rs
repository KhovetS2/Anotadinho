//! O fio entre duas máquinas: quadros com tamanho na frente, cifrados
//! depois do aperto de mão, e as mensagens que passam por eles.

use std::io::{Read, Write};
use std::net::TcpStream;

use anotadinho_core::sincronia::Manifesto;
use ring::aead;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

/// Muda quando o protocolo muda de um jeito que a versão velha não entende.
pub const VERSAO: u32 = 1;

/// Teto de um quadro. Um lote de arquivos é cortado bem antes disso; o teto
/// existe pra um número de tamanho corrompido não alocar 4 GiB.
const MAXIMO: usize = 96 * 1024 * 1024;

/// Primeira mensagem, às claras: quem chega e o que quer.
#[derive(Debug, Serialize, Deserialize)]
pub enum Ola {
    Sincronizar { versao: u32, id: String, nome: String, porta: u16, nonce: String },
    Parear { versao: u32, id: String, nome: String, porta: u16, msg: String },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Resposta {
    Aceito { id: String, nome: String, nonce: String },
    ParearAceito { id: String, nome: String, msg: String },
    Recusado(String),
}

/// Um arquivo indo de um lado pro outro. `antes` é o hash que quem manda
/// acha que está no disco de lá (`None`: não existe). Se o disco mudou no
/// meio, a escrita é recusada em vez de passar por cima.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gravacao {
    pub caminho: String,
    pub conteudo: String,
    pub antes: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Pedido {
    Manifesto,
    Ler(Vec<String>),
    Aplicar { gravar: Vec<Gravacao>, apagar: Vec<(String, String)> },
    Concluir { base: Manifesto, quando: String },
    /// Do servidor, no pareamento: o segredo longo que os dois vão guardar.
    Segredo(String),
    Tchau,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Retorno {
    Manifesto { arquivos: Manifesto, base: Manifesto },
    Arquivos(Vec<(String, String)>),
    Aplicado { recusados: Vec<String> },
    Ok,
    Erro(String),
}

pub struct Canal {
    s: TcpStream,
    cifra: Option<crate::cripto::Chaves>,
    enviados: u64,
    recebidos: u64,
    sou_cliente: bool,
}

fn nonce(direcao: u32, n: u64) -> aead::Nonce {
    let mut b = [0u8; 12];
    b[..4].copy_from_slice(&direcao.to_be_bytes());
    b[4..].copy_from_slice(&n.to_be_bytes());
    aead::Nonce::assume_unique_for_key(b)
}

impl Canal {
    pub fn novo(s: TcpStream, sou_cliente: bool) -> Self {
        let _ = s.set_nodelay(true);
        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(60)));
        let _ = s.set_write_timeout(Some(std::time::Duration::from_secs(60)));
        Self { s, cifra: None, enviados: 0, recebidos: 0, sou_cliente }
    }

    pub fn par(&self) -> Option<std::net::SocketAddr> {
        self.s.peer_addr().ok()
    }

    /// Daqui em diante, tudo cifrado e autenticado.
    pub fn cifrar(&mut self, chaves: crate::cripto::Chaves) {
        self.cifra = Some(chaves);
    }

    pub fn chaves(&self) -> Option<&crate::cripto::Chaves> {
        self.cifra.as_ref()
    }

    fn direcoes(&self) -> (u32, u32) {
        if self.sou_cliente { (1, 2) } else { (2, 1) }
    }

    pub fn enviar<T: Serialize>(&mut self, msg: &T) -> Result<(), String> {
        let mut bytes = serde_json::to_vec(msg).map_err(|e| e.to_string())?;
        if let Some(c) = &self.cifra {
            let n = nonce(self.direcoes().0, self.enviados);
            c.envio.seal_in_place_append_tag(n, aead::Aad::empty(), &mut bytes).map_err(|_| "falha ao cifrar".to_string())?;
            self.enviados += 1;
        }
        if bytes.len() > MAXIMO {
            return Err("mensagem grande demais".into());
        }
        self.s.write_all(&(bytes.len() as u32).to_be_bytes()).map_err(erro_de_rede)?;
        self.s.write_all(&bytes).map_err(erro_de_rede)?;
        self.s.flush().map_err(erro_de_rede)
    }

    pub fn receber<T: DeserializeOwned>(&mut self) -> Result<T, String> {
        let mut tam = [0u8; 4];
        self.s.read_exact(&mut tam).map_err(erro_de_rede)?;
        let tam = u32::from_be_bytes(tam) as usize;
        if tam > MAXIMO {
            return Err("o outro lado mandou um quadro grande demais".into());
        }
        let mut bytes = vec![0u8; tam];
        self.s.read_exact(&mut bytes).map_err(erro_de_rede)?;
        if let Some(c) = &self.cifra {
            let n = nonce(self.direcoes().1, self.recebidos);
            let claro = c
                .recebe
                .open_in_place(n, aead::Aad::empty(), &mut bytes)
                .map_err(|_| "mensagem adulterada ou fora de ordem — conexão encerrada".to_string())?
                .len();
            bytes.truncate(claro);
            self.recebidos += 1;
        }
        serde_json::from_slice(&bytes).map_err(|e| format!("mensagem ilegível: {e}"))
    }
}

fn erro_de_rede(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset => "a outra máquina fechou a conexão".into(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => "a outra máquina parou de responder".into(),
        _ => format!("rede: {e}"),
    }
}
