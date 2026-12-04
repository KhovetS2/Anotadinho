//! Achar os Anotadinhos da rede sem digitar endereço: cada um que atende
//! anuncia por broadcast UDP quem é e em que porta.
//!
//! O anúncio só diz que alguém está ali. Quem é de verdade só se sabe no
//! aperto de mão, com o segredo do par — um anúncio falso não leva a nada.

use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const PORTA: u16 = 47390;
const INTERVALO: Duration = Duration::from_secs(3);
/// Sem anúncio há mais que isso, a máquina saiu da lista.
const VALIDADE: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Anuncio {
    anotadinho: u32,
    id: String,
    nome: String,
    porta: u16,
}

/// Uma máquina que anunciou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visto {
    pub id: String,
    pub nome: String,
    /// `ip:porta` do servidor dela.
    pub endereco: String,
}

/// Anuncia esta máquina enquanto existir.
pub struct Farol {
    parar: Arc<AtomicBool>,
}

impl Farol {
    pub fn acender(id: String, nome: String, porta: u16) -> Result<Self, String> {
        let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| format!("anúncio: {e}"))?;
        s.set_broadcast(true).map_err(|e| format!("anúncio: {e}"))?;
        let parar = Arc::new(AtomicBool::new(false));
        let p = parar.clone();
        let msg = serde_json::to_vec(&Anuncio { anotadinho: 1, id, nome, porta }).unwrap_or_default();
        std::thread::spawn(move || {
            while !p.load(Ordering::Relaxed) {
                let _ = s.send_to(&msg, (Ipv4Addr::BROADCAST, PORTA));
                // A mesma máquina também se ouve: dois vaults no mesmo PC.
                let _ = s.send_to(&msg, (Ipv4Addr::LOCALHOST, PORTA));
                std::thread::sleep(INTERVALO);
            }
        });
        Ok(Self { parar })
    }
}

impl Drop for Farol {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}

fn socket_de_escuta() -> Result<UdpSocket, String> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).map_err(|e| e.to_string())?;
    // A janela e o CLI escutando ao mesmo tempo na mesma porta.
    s.set_reuse_address(true).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    s.set_reuse_port(true).map_err(|e| e.to_string())?;
    s.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORTA)).into())
        .map_err(|e| format!("não consegui escutar a porta {PORTA}: {e}"))?;
    let s: UdpSocket = s.into();
    s.set_read_timeout(Some(Duration::from_millis(400))).map_err(|e| e.to_string())?;
    Ok(s)
}

type Vistos = Arc<Mutex<BTreeMap<String, (Visto, Instant)>>>;

/// Escuta os anúncios enquanto existir.
pub struct Ouvinte {
    vistos: Vistos,
    parar: Arc<AtomicBool>,
}

impl Ouvinte {
    pub fn escutar(meu_id: String) -> Result<Self, String> {
        let s = socket_de_escuta()?;
        let vistos: Vistos = Default::default();
        let parar = Arc::new(AtomicBool::new(false));
        let (v, p) = (vistos.clone(), parar.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while !p.load(Ordering::Relaxed) {
                let Ok((n, de)) = s.recv_from(&mut buf) else { continue };
                let Ok(a) = serde_json::from_slice::<Anuncio>(&buf[..n]) else { continue };
                if a.anotadinho != 1 || a.id == meu_id {
                    continue;
                }
                let visto = Visto { id: a.id.clone(), nome: a.nome, endereco: SocketAddr::new(de.ip(), a.porta).to_string() };
                v.lock().unwrap().insert(a.id, (visto, Instant::now()));
            }
        });
        Ok(Self { vistos, parar })
    }

    /// Quem anunciou há pouco.
    pub fn vistos(&self) -> Vec<Visto> {
        let mut g = self.vistos.lock().unwrap();
        g.retain(|_, (_, quando)| quando.elapsed() < VALIDADE);
        g.values().map(|(v, _)| v.clone()).collect()
    }
}

impl Drop for Ouvinte {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}

/// Escuta por um tempo e devolve quem apareceu.
pub fn procurar(meu_id: &str, por: Duration) -> Result<Vec<Visto>, String> {
    let o = Ouvinte::escutar(meu_id.to_string())?;
    std::thread::sleep(por);
    Ok(o.vistos())
}

/// Atualiza o endereço dos pares que apareceram: o IP muda (DHCP) e o par
/// continua achável sem pareamento novo.
pub fn atualizar_pares(estado: &crate::Estado, vistos: &[Visto]) -> Result<(), String> {
    let mut pares = estado.pares();
    let mut mudou = false;
    for p in &mut pares {
        if let Some(v) = vistos.iter().find(|v| v.id == p.id) {
            if p.endereco.as_deref() != Some(v.endereco.as_str()) {
                p.endereco = Some(v.endereco.clone());
                mudou = true;
            }
        }
    }
    if mudou {
        estado.gravar_pares(&pares)?;
    }
    Ok(())
}
