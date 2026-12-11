//! As peças juntas: áudio → texto → ações.
//!
//! Quem usa (janela, TUI, CLI) só conhece `Ditado`; qual transcritor e
//! qual intérprete estão por baixo sai da configuração. É aqui que o LLM
//! pequeno entra sem ninguém mais mudar.

use std::path::Path;

use serde::Serialize;

use crate::audio::Audio;
use crate::config::Config;
use crate::interprete::{Acao, Contexto, Interprete, Literal};
use crate::transcricao::{Transcritor, WhisperCli};

/// O que saiu de uma fala.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resultado {
    /// O que o transcritor ouviu, como ouviu.
    pub texto: String,
    pub acoes: Vec<Acao>,
    /// Quem fez cada parte, pra mensagem: "whisper (small-q5_1) · direto".
    pub por: String,
}

pub struct Ditado {
    pub transcritor: Box<dyn Transcritor>,
    pub interprete: Box<dyn Interprete>,
    pub idioma: String,
}

/// Por que não dá pra ditar ainda, em frase que diz o que fazer.
pub fn o_que_falta(config: &Config, pasta_de_dados: &Path, whisper: Option<&str>) -> Option<String> {
    if whisper.is_none() {
        return Some(
            "falta o whisper-cli: no Linux, compile o whisper.cpp (`cmake -B build && cmake --build build -j`) e indique o build/bin/whisper-cli nas configurações de voz — o pacote whisper-cpp do Fedora só traz a biblioteca, sem o programa; no Windows, baixe o whisper-bin-x64.zip das releases do whisper.cpp e ponha o whisper-cli.exe ao lado do Anotadinho (ou indique o caminho nas configurações de voz)"
                .into(),
        );
    }
    let modelo = crate::modelos::caminho(&config.modelo, pasta_de_dados);
    if !modelo.is_file() {
        return Some(match crate::modelos::do_catalogo(&config.modelo) {
            Some(m) => format!("falta baixar o modelo {} ({} MB)", m.nome, m.megabytes),
            None => format!("o modelo {} não existe", modelo.display()),
        });
    }
    None
}

impl Ditado {
    /// Monta pela configuração. `whisper`: o executável já achado
    /// (`transcricao::achar_whisper`), por parâmetro pra o teste não
    /// depender da máquina.
    pub fn da_config(config: &Config, pasta_de_dados: &Path, whisper: Option<String>) -> Result<Self, String> {
        if let Some(falta) = o_que_falta(config, pasta_de_dados, whisper.as_deref()) {
            return Err(falta);
        }
        let transcritor = WhisperCli {
            executavel: whisper.unwrap_or_default(),
            modelo: crate::modelos::caminho(&config.modelo, pasta_de_dados),
            threads: config.threads,
        };
        let interprete: Box<dyn Interprete> = match &config.interprete {
            Some(llm) => Box::new(llm.clone()),
            None => Box::new(Literal),
        };
        Ok(Self { transcritor: Box::new(transcritor), interprete, idioma: config.idioma.clone() })
    }

    /// Da fala às ações. Silêncio é erro dito, não texto inventado.
    pub fn processar(&self, audio: &Audio, ctx: &Contexto) -> Result<Resultado, String> {
        if audio.silencio() {
            return Err("não ouvi nada: confira o microfone e fale mais perto".into());
        }
        let texto = self.transcritor.transcrever(audio, &self.idioma)?;
        if texto.trim().is_empty() {
            return Err("o áudio chegou, mas não reconheci fala nele".into());
        }
        let acoes = self.interprete.interpretar(&texto, ctx)?;
        Ok(Resultado { texto, acoes, por: format!("{} · {}", self.transcritor.nome(), self.interprete.nome()) })
    }
}
