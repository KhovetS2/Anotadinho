//! A configuração da voz e onde ficam os modelos — por máquina, nunca no
//! vault: o caminho de um programa a executar não pode vir de uma página
//! sincronizada ou de um repositório de outra pessoa (a mesma regra do
//! agente). Um arquivo só, lido pela janela, pela TUI e pelo CLI.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::interprete::LlmLocal;

/// O que a pessoa escolheu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// O `whisper-cli` (caminho ou nome). Vazio: procura sozinho.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executavel: Option<String>,
    /// Nome do catálogo (`small-q5_1`) ou caminho de um `.bin`.
    #[serde(default = "modelo_padrao")]
    pub modelo: String,
    /// "pt", "en"… ou "auto".
    #[serde(default = "idioma_padrao")]
    pub idioma: String,
    #[serde(default)]
    pub threads: u32,
    /// O microfone pelo nome; vazio, o padrão do sistema.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub microfone: Option<String>,
    /// O LLM pequeno que interpreta a fala. Sem ele, a fala vai como veio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interprete: Option<LlmLocal>,
}

fn modelo_padrao() -> String {
    crate::modelos::PADRAO.into()
}

fn idioma_padrao() -> String {
    "pt".into()
}

impl Default for Config {
    fn default() -> Self {
        Self { executavel: None, modelo: modelo_padrao(), idioma: idioma_padrao(), threads: 0, microfone: None, interprete: None }
    }
}

fn sem_barra(s: &str) -> &str {
    s.trim_end_matches(['/', '\\'])
}

/// As pastas da voz: (configuração, dados). No Windows, `%APPDATA%` e
/// `%LOCALAPPDATA%` (modelo de 500 MB não vai pro perfil que viaja); no
/// Unix, `XDG_CONFIG_HOME`/`~/.config` e `XDG_DATA_HOME`/`~/.local/share`.
/// O ambiente e o sistema entram por parâmetro.
pub fn pastas(env: impl Fn(&str) -> Option<String>, windows: bool) -> Option<(PathBuf, PathBuf)> {
    let env = |n: &str| env(n).filter(|v| !v.trim().is_empty());
    let sep = if windows { "\\" } else { "/" };
    let (config, dados) = if windows {
        let app = env("APPDATA")?;
        let local = env("LOCALAPPDATA").unwrap_or_else(|| app.clone());
        (app, local)
    } else {
        let casa = env("HOME");
        let config = env("XDG_CONFIG_HOME").or_else(|| casa.as_ref().map(|h| format!("{}/.config", sem_barra(h))))?;
        let dados = env("XDG_DATA_HOME").or_else(|| casa.as_ref().map(|h| format!("{}/.local/share", sem_barra(h))))?;
        (config, dados)
    };
    Some((
        PathBuf::from(format!("{}{sep}anotadinho", sem_barra(&config))),
        PathBuf::from(format!("{}{sep}anotadinho{sep}voz", sem_barra(&dados))),
    ))
}

/// `pastas` com o ambiente de verdade.
pub fn pastas_do_sistema() -> Result<(PathBuf, PathBuf), String> {
    pastas(|n| std::env::var(n).ok(), cfg!(windows)).ok_or_else(|| "não sei onde guardar a configuração da voz (sem HOME/APPDATA)".to_string())
}

impl Config {
    pub fn arquivo(pasta_de_config: &Path) -> PathBuf {
        pasta_de_config.join("voz.json")
    }

    /// Sem arquivo, ou ilegível, vale o padrão.
    pub fn ler(pasta_de_config: &Path) -> Self {
        std::fs::read_to_string(Self::arquivo(pasta_de_config))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn gravar(&self, pasta_de_config: &Path) -> Result<(), String> {
        std::fs::create_dir_all(pasta_de_config).map_err(|e| format!("{}: {e}", pasta_de_config.display()))?;
        let arq = Self::arquivo(pasta_de_config);
        let tmp = arq.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &arq).map_err(|e| format!("{}: {e}", arq.display()))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn env(pares: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |n| pares.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_string())
    }

    #[test]
    fn pastas_por_sistema() {
        let (c, d) = pastas(env(&[("HOME", "/home/x/")]), false).unwrap();
        assert_eq!((c.to_str().unwrap(), d.to_str().unwrap()), ("/home/x/.config/anotadinho", "/home/x/.local/share/anotadinho/voz"));
        let (c, d) = pastas(env(&[("XDG_CONFIG_HOME", "/c"), ("XDG_DATA_HOME", "/d"), ("HOME", "/h")]), false).unwrap();
        assert_eq!((c.to_str().unwrap(), d.to_str().unwrap()), ("/c/anotadinho", "/d/anotadinho/voz"));
        let (c, d) = pastas(env(&[("APPDATA", r"C:\U\R"), ("LOCALAPPDATA", r"C:\U\L"), ("HOME", "/h")]), true).unwrap();
        assert_eq!((c.to_str().unwrap(), d.to_str().unwrap()), (r"C:\U\R\anotadinho", r"C:\U\L\anotadinho\voz"));
        assert!(pastas(env(&[("HOME", "/h")]), true).is_none(), "Windows sem APPDATA não inventa pasta");
    }

    #[test]
    fn config_vai_e_volta_e_arquivo_ruim_vale_o_padrao() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Config::ler(dir.path()), Config::default());
        let c = Config { idioma: "en".into(), interprete: Some(LlmLocal { url: "http://127.0.0.1:8080/v1".into(), modelo: "qwen".into() }), ..Config::default() };
        c.gravar(dir.path()).unwrap();
        assert_eq!(Config::ler(dir.path()), c);
        std::fs::write(Config::arquivo(dir.path()), "{ quebrado").unwrap();
        assert_eq!(Config::ler(dir.path()), Config::default());
        // Campo faltando não derruba o resto.
        std::fs::write(Config::arquivo(dir.path()), r#"{"idioma":"es"}"#).unwrap();
        assert_eq!(Config::ler(dir.path()).modelo, crate::modelos::PADRAO);
    }
}
