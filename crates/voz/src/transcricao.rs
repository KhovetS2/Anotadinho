//! Áudio → texto. A interface é `Transcritor`; a primeira implementação é
//! o `whisper-cli` do whisper.cpp, chamado como programa externo.
//!
//! Programa externo, e não biblioteca linkada, pelo mesmo motivo dos
//! agentes: o whisper.cpp é C++ com CMake, e compilá-lo dentro do build
//! cruzado pro Windows (mingw, sem MSVC) não tem receita. O binário oficial
//! do Windows já vem pronto, e o instalador do app não cresce pra quem
//! não usa voz. No Linux é preciso compilar: o pacote `whisper-cpp` do
//! Fedora 45 só traz a `libwhisper`, sem o programa (ciclo 551).

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::audio::{Audio, TAXA_DO_WHISPER};

/// Quem transforma fala em texto. Trocar de motor (whisper local, um
/// servidor, a nuvem) é trocar a implementação; o resto não muda.
pub trait Transcritor: Send + Sync {
    /// Pra mensagens: "whisper (small-q5_1)".
    fn nome(&self) -> String;
    /// `idioma`: código ISO ("pt") ou "auto".
    fn transcrever(&self, audio: &Audio, idioma: &str) -> Result<String, String>;
}

/// Os nomes do programa, na ordem: o do whisper.cpp atual; o que algumas
/// distribuições usam; o antigo.
pub const NOMES_DO_WHISPER: &[&str] = &["whisper-cli", "whisper-cpp", "whisper.cpp"];

/// Onde está o `whisper-cli`: o configurado (caminho ou nome), senão ao
/// lado do app, senão no `PATH`. O sistema e o disco entram por parâmetro.
pub fn localizar_whisper(
    configurado: Option<&str>,
    executavel_atual: Option<&Path>,
    path_env: &str,
    windows: bool,
    existe: impl Fn(&Path) -> bool,
) -> Option<String> {
    if let Some(c) = configurado.map(str::trim).filter(|c| !c.is_empty()) {
        return anotadinho_core::agente::resolver_executavel(c, path_env, "", windows, &existe);
    }
    NOMES_DO_WHISPER
        .iter()
        .find_map(|n| anotadinho_core::agente::localizar_programa(n, executavel_atual, path_env, windows, &existe))
}

/// `localizar_whisper` com o processo de verdade. O `PATH` é o do shell
/// de login: o app aberto pelo menu não herda o do terminal, e o
/// `whisper-cli` instalado em `~/.local/bin` sumiria (o mesmo do ciclo 528).
pub fn achar_whisper(configurado: Option<&str>) -> Option<String> {
    let path_env = anotadinho_vault::processo::path_do_usuario();
    localizar_whisper(configurado, std::env::current_exe().ok().as_deref(), path_env, cfg!(windows), |p| p.is_file())
}

/// O texto que o whisper imprimiu, limpo: sem as marcas entre colchetes
/// (`[BLANK_AUDIO]`, `[Música]`), linhas juntas com espaço.
pub fn limpar_saida(bruta: &str) -> String {
    let mut fora = String::new();
    for linha in bruta.lines() {
        let mut sem_marcas = String::new();
        let mut dentro = 0usize;
        for c in linha.chars() {
            match c {
                '[' => dentro += 1,
                ']' if dentro > 0 => dentro -= 1,
                _ if dentro == 0 => sem_marcas.push(c),
                _ => {}
            }
        }
        // A marca que sai do meio deixa dois espaços no lugar.
        let t = sem_marcas.split_whitespace().collect::<Vec<_>>().join(" ");
        if !t.is_empty() {
            if !fora.is_empty() {
                fora.push(' ');
            }
            fora.push_str(&t);
        }
    }
    fora
}

/// O `whisper-cli` do whisper.cpp.
#[derive(Debug, Clone)]
pub struct WhisperCli {
    pub executavel: String,
    pub modelo: PathBuf,
    /// 0: deixa o whisper decidir.
    pub threads: u32,
}

impl WhisperCli {
    /// Os argumentos de uma chamada. `-nt`: sem marcas de tempo; `-np`: sem
    /// os logs do modelo; o texto puro fica no stdout.
    pub fn argumentos(&self, wav: &Path, idioma: &str) -> Vec<String> {
        let mut a = vec![
            "-m".into(),
            self.modelo.to_string_lossy().into_owned(),
            "-f".into(),
            wav.to_string_lossy().into_owned(),
            "-l".into(),
            if idioma.trim().is_empty() { "auto".into() } else { idioma.trim().to_string() },
            "-nt".into(),
            "-np".into(),
        ];
        if self.threads > 0 {
            a.push("-t".into());
            a.push(self.threads.to_string());
        }
        a
    }
}

/// Um arquivo temporário que some ao sair de escopo, inclusive no erro.
struct Temporario(PathBuf);

impl Drop for Temporario {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Transcritor for WhisperCli {
    fn nome(&self) -> String {
        let modelo = self.modelo.file_stem().map(|s| s.to_string_lossy().trim_start_matches("ggml-").to_string()).unwrap_or_default();
        format!("whisper ({modelo})")
    }

    fn transcrever(&self, audio: &Audio, idioma: &str) -> Result<String, String> {
        if !self.modelo.is_file() {
            return Err(format!("o modelo {} não está baixado", self.modelo.display()));
        }
        let unico = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let wav = Temporario(std::env::temp_dir().join(format!("anotadinho-voz-{}-{unico}.wav", std::process::id())));
        std::fs::write(&wav.0, audio.na_taxa(TAXA_DO_WHISPER).wav()).map_err(|e| format!("não gravei o áudio temporário: {e}"))?;
        let exe = anotadinho_core::agente::executavel_para_spawn(&self.executavel);
        let mut cmd = Command::new(&exe);
        cmd.args(self.argumentos(&wav.0, idioma));
        anotadinho_vault::processo::com_path_do_usuario(&mut cmd);
        let saida = cmd.output().map_err(|e| format!("não consegui rodar {}: {e}", self.executavel))?;
        if !saida.status.success() {
            let erro = String::from_utf8_lossy(&saida.stderr);
            let ultima = erro.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("sem mensagem").trim();
            return Err(format!("o whisper falhou ({}): {ultima}", saida.status));
        }
        Ok(limpar_saida(&String::from_utf8_lossy(&saida.stdout)))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_saida_perde_marcas_e_quebras() {
        assert_eq!(limpar_saida(" Criar uma tarefa\n\n no projeto.\n[BLANK_AUDIO]\n"), "Criar uma tarefa no projeto.");
        assert_eq!(limpar_saida("[Música] olá [risos] mundo"), "olá mundo");
        assert_eq!(limpar_saida("[BLANK_AUDIO]"), "");
    }

    #[test]
    fn acha_o_configurado_o_vizinho_e_o_do_path_com_windows_por_parametro() {
        let existe = |ps: &'static [&'static str]| move |p: &Path| ps.contains(&p.to_string_lossy().as_ref());
        // Ao lado do app ganha do PATH.
        let r = localizar_whisper(None, Some(Path::new("/opt/anot/anotadinho")), "/usr/bin", false, existe(&["/opt/anot/whisper-cli", "/usr/bin/whisper-cli"]));
        assert_eq!(r.as_deref(), Some("/opt/anot/whisper-cli"));
        // O nome que a distribuição usa também vale.
        let r = localizar_whisper(None, None, "/usr/bin", false, existe(&["/usr/bin/whisper-cpp"]));
        assert_eq!(r.as_deref(), Some("/usr/bin/whisper-cpp"));
        // Windows: separador `;`, `.exe` acrescentado.
        let r = localizar_whisper(None, Some(Path::new(r"C:\App\anotadinho.exe")), r"C:\bin", true, existe(&[r"C:\App\whisper-cli.exe"]));
        assert_eq!(r.as_deref(), Some(r"C:\App\whisper-cli.exe"));
        // O configurado manda, e configurado inexistente não cai pro PATH.
        let r = localizar_whisper(Some("/meu/whisper"), None, "/usr/bin", false, existe(&["/meu/whisper", "/usr/bin/whisper-cli"]));
        assert_eq!(r.as_deref(), Some("/meu/whisper"));
        assert_eq!(localizar_whisper(Some("/nao/ha"), None, "/usr/bin", false, existe(&["/usr/bin/whisper-cli"])), None);
        assert_eq!(localizar_whisper(None, None, "/usr/bin", false, existe(&[])), None);
    }

    #[test]
    fn argumentos_pedem_texto_puro() {
        let w = WhisperCli { executavel: "whisper-cli".into(), modelo: "/m/ggml-small-q5_1.bin".into(), threads: 4 };
        let a = w.argumentos(Path::new("/t/a.wav"), "pt");
        assert_eq!(a, ["-m", "/m/ggml-small-q5_1.bin", "-f", "/t/a.wav", "-l", "pt", "-nt", "-np", "-t", "4"]);
        assert_eq!(w.nome(), "whisper (small-q5_1)");
        assert!(w.argumentos(Path::new("a.wav"), " ").contains(&"auto".to_string()));
    }
}
