//! Os modelos do whisper que o app sabe baixar.
//!
//! Baixados sob demanda, pra pasta de dados da máquina: o instalador não
//! carrega meio giga pra quem nunca vai ditar.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

/// Um modelo do catálogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Modelo {
    pub nome: &'static str,
    pub arquivo: &'static str,
    /// Aproximado, pra a pessoa decidir antes de baixar.
    pub megabytes: u32,
    pub descricao: &'static str,
}

const BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";

/// O padrão: bom em português sem pedir máquina forte.
pub const PADRAO: &str = "small-q5_1";

pub const CATALOGO: &[Modelo] = &[
    Modelo { nome: "base", arquivo: "ggml-base.bin", megabytes: 148, descricao: "rápido, erra bastante em português; bom pra testar" },
    Modelo { nome: "small-q5_1", arquivo: "ggml-small-q5_1.bin", megabytes: 190, descricao: "o padrão: bom em português em qualquer máquina" },
    Modelo {
        nome: "large-v3-turbo-q5_0",
        arquivo: "ggml-large-v3-turbo-q5_0.bin",
        megabytes: 574,
        descricao: "o melhor em português; mais lento sem placa de vídeo",
    },
];

pub fn do_catalogo(nome: &str) -> Option<&'static Modelo> {
    CATALOGO.iter().find(|m| m.nome == nome || m.arquivo == nome)
}

impl Modelo {
    pub fn url(&self) -> String {
        format!("{BASE_URL}{}", self.arquivo)
    }
}

/// Onde o modelo configurado está (ou estaria): nome do catálogo dentro da
/// pasta de modelos; caminho, como veio.
pub fn caminho(configurado: &str, pasta_de_dados: &Path) -> PathBuf {
    match do_catalogo(configurado) {
        Some(m) => pasta_de_dados.join("modelos").join(m.arquivo),
        None => PathBuf::from(configurado),
    }
}

/// Baixa um modelo do catálogo. Vai pra `.parcial` e só troca de nome no
/// fim: download interrompido não deixa um `.bin` quebrado que o whisper
/// tentaria carregar. `progresso(baixados, total)`.
pub fn baixar(nome: &str, pasta_de_dados: &Path, progresso: impl FnMut(u64, Option<u64>)) -> Result<PathBuf, String> {
    let m = do_catalogo(nome).ok_or_else(|| format!("não conheço o modelo {nome}: {}", nomes()))?;
    baixar_de(&m.url(), &caminho(m.nome, pasta_de_dados), progresso)
}

/// Os nomes do catálogo, pra mensagem de erro.
pub fn nomes() -> String {
    CATALOGO.iter().map(|m| m.nome).collect::<Vec<_>>().join(", ")
}

/// O download em si, separado pra o teste apontar pra um servidor local.
pub fn baixar_de(url: &str, destino: &Path, mut progresso: impl FnMut(u64, Option<u64>)) -> Result<PathBuf, String> {
    if let Some(pai) = destino.parent() {
        std::fs::create_dir_all(pai).map_err(|e| format!("{}: {e}", pai.display()))?;
    }
    let resposta = ureq::get(url).call().map_err(|e| format!("não consegui baixar {url}: {e}"))?;
    let total = resposta.header("Content-Length").and_then(|v| v.parse::<u64>().ok());
    let parcial = destino.with_extension("parcial");
    let mut arq = std::fs::File::create(&parcial).map_err(|e| format!("{}: {e}", parcial.display()))?;
    let mut leitor = resposta.into_reader();
    let mut buf = vec![0u8; 256 * 1024];
    let mut baixados = 0u64;
    loop {
        let n = match leitor.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                let _ = std::fs::remove_file(&parcial);
                return Err(format!("o download parou: {e}"));
            }
        };
        arq.write_all(&buf[..n]).map_err(|e| format!("{}: {e}", parcial.display()))?;
        baixados += n as u64;
        progresso(baixados, total);
    }
    drop(arq);
    if total.is_some_and(|t| t != baixados) {
        let _ = std::fs::remove_file(&parcial);
        return Err(format!("o download veio incompleto ({baixados} de {} bytes)", total.unwrap_or(0)));
    }
    std::fs::rename(&parcial, destino).map_err(|e| format!("{}: {e}", destino.display()))?;
    Ok(destino.to_path_buf())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn catalogo_e_caminhos() {
        assert!(do_catalogo(PADRAO).is_some(), "o padrão está no catálogo");
        let p = caminho("small-q5_1", Path::new("/d"));
        assert_eq!(p, PathBuf::from("/d/modelos/ggml-small-q5_1.bin"));
        assert_eq!(caminho("/meus/ggml-x.bin", Path::new("/d")), PathBuf::from("/meus/ggml-x.bin"));
        assert!(do_catalogo("ggml-base.bin").is_some(), "pelo nome do arquivo também");
        assert!(do_catalogo("large-v3-turbo-q5_0").unwrap().url().starts_with("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/"));
    }

    /// Um servidor HTTP de um pedido só: o corpo, com ou sem mentir o
    /// tamanho.
    fn servir(corpo: Vec<u8>, tamanho_dito: usize) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let end = l.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut lixo = [0u8; 1024];
            let _ = s.read(&mut lixo);
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {tamanho_dito}\r\nConnection: close\r\n\r\n");
            let _ = s.write_all(&corpo);
        });
        format!("http://{end}/m.bin")
    }

    #[test]
    fn baixa_inteiro_e_recusa_pela_metade() {
        let dir = tempfile::tempdir().unwrap();
        let destino = dir.path().join("modelos/m.bin");
        let corpo = vec![7u8; 300_000];
        let mut visto = 0;
        baixar_de(&servir(corpo.clone(), corpo.len()), &destino, |b, t| {
            visto = b;
            assert_eq!(t, Some(300_000));
        })
        .unwrap();
        assert_eq!(std::fs::read(&destino).unwrap(), corpo);
        assert_eq!(visto, 300_000);
        let outro = dir.path().join("modelos/metade.bin");
        let erro = baixar_de(&servir(vec![1u8; 1000], 5000), &outro, |_, _| {}).unwrap_err();
        assert!(erro.contains("incompleto") || erro.contains("parou"), "{erro}");
        assert!(!outro.exists() && !outro.with_extension("parcial").exists(), "nada pela metade fica no disco");
    }
}
