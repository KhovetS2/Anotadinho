//! As peças de criptografia, todas do `ring` (e o PAKE do `spake2`).
//!
//! Cada sessão deriva, do segredo do par e de dois sorteios (um de cada
//! lado), quatro chaves: uma de cifra por direção e uma de prova por lado.
//! Sorteio novo a cada sessão: gravar e repetir uma conversa não serve de
//! nada pra quem escutou.

use ring::{aead, digest, hkdf, hmac, rand::SecureRandom};

pub fn aleatorio<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    ring::rand::SystemRandom::new().fill(&mut b).expect("o sistema não deu números aleatórios");
    b
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 em hex: o "hash" de todo manifesto.
pub fn hash(bytes: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, bytes).as_ref())
}

struct Tamanho(usize);

impl hkdf::KeyType for Tamanho {
    fn len(&self) -> usize {
        self.0
    }
}

fn expandir(prk: &hkdf::Prk, rotulo: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    prk.expand(&[rotulo], Tamanho(32)).and_then(|o| o.fill(&mut out)).expect("HKDF de 32 bytes");
    out
}

/// As chaves de uma sessão, do ponto de vista de um dos lados.
pub struct Chaves {
    pub envio: aead::LessSafeKey,
    pub recebe: aead::LessSafeKey,
    prova_minha: hmac::Key,
    prova_dele: hmac::Key,
    contexto: Vec<u8>,
}

pub fn derivar(segredo: &[u8], nonce_cliente: &[u8], nonce_servidor: &[u8], sou_cliente: bool) -> Chaves {
    let mut sal = nonce_cliente.to_vec();
    sal.extend_from_slice(nonce_servidor);
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &sal).extract(segredo);
    let chave = |r: &[u8]| aead::LessSafeKey::new(aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &expandir(&prk, r)).expect("chave de 32 bytes"));
    let prova = |r: &[u8]| hmac::Key::new(hmac::HMAC_SHA256, &expandir(&prk, r));
    let (c2s, s2c) = (chave(b"anotadinho cifra c2s"), chave(b"anotadinho cifra s2c"));
    let (pc, ps) = (prova(b"anotadinho prova c"), prova(b"anotadinho prova s"));
    let (envio, recebe, prova_minha, prova_dele) = if sou_cliente { (c2s, s2c, pc, ps) } else { (s2c, c2s, ps, pc) };
    Chaves { envio, recebe, prova_minha, prova_dele, contexto: sal }
}

impl Chaves {
    /// O que este lado manda pra mostrar que sabe o segredo.
    pub fn prova(&self) -> Vec<u8> {
        hmac::sign(&self.prova_minha, &self.contexto).as_ref().to_vec()
    }

    /// Confere a prova do outro lado, em tempo constante.
    pub fn conferir(&self, prova: &[u8]) -> bool {
        hmac::verify(&self.prova_dele, &self.contexto, prova).is_ok()
    }
}

/// O código de pareamento: 10 símbolos de um alfabeto sem 0/O e 1/I.
pub fn codigo_novo() -> String {
    const ALFABETO: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    let b = aleatorio::<10>();
    let s: String = b.iter().map(|x| ALFABETO[(*x as usize) % ALFABETO.len()] as char).collect();
    format!("{}-{}", &s[..5], &s[5..])
}

/// O código como a pessoa digitou: sem traço, espaço nem caixa.
pub fn normalizar_codigo(c: &str) -> String {
    c.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn os_dois_lados_chegam_nas_mesmas_chaves_e_a_prova_errada_falha() {
        let (nc, ns) = (aleatorio::<32>(), aleatorio::<32>());
        let c = derivar(b"segredo", &nc, &ns, true);
        let s = derivar(b"segredo", &nc, &ns, false);
        assert!(s.conferir(&c.prova()) && c.conferir(&s.prova()));
        // A prova de um lado não serve como a do outro.
        assert!(!c.conferir(&c.prova()));
        let intruso = derivar(b"outro", &nc, &ns, true);
        assert!(!s.conferir(&intruso.prova()));
    }

    #[test]
    fn codigo_tem_formato_e_normaliza() {
        let c = codigo_novo();
        assert_eq!(c.len(), 11);
        assert_eq!(normalizar_codigo(&c.to_lowercase().replace('-', " ")), c.replace('-', ""));
    }
}
