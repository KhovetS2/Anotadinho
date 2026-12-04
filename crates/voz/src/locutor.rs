//! Texto → fala: a última peça da conversa por voz (a resposta do agente
//! lida em voz alta). Só a interface e a forma mais simples, um programa
//! externo — Piper com voz pt_BR, `espeak-ng`, ou a fala do sistema pelo
//! PowerShell no Windows. Ligar isso à conversa é um passo seguinte.

use std::process::{Command, Stdio};
use std::sync::Mutex;

/// Quem fala.
pub trait Locutor: Send + Sync {
    fn falar(&self, texto: &str) -> Result<(), String>;
    /// Cala a fala em andamento.
    fn parar(&self);
}

/// Corta o texto em frases: falar frase a frase enquanto o agente ainda
/// escreve é o que faz a resposta parecer imediata. Blocos de código não
/// se leem em voz alta.
pub fn frases(texto: &str) -> Vec<String> {
    let mut fora = Vec::new();
    let mut atual = String::new();
    let mut no_codigo = false;
    for linha in texto.lines() {
        if linha.trim_start().starts_with("```") {
            no_codigo = !no_codigo;
            continue;
        }
        if no_codigo {
            continue;
        }
        let linha = linha.trim().trim_start_matches(['#', '-', '*', '>']).trim();
        for c in linha.chars() {
            if matches!(c, '*' | '`' | '_') {
                continue;
            }
            atual.push(c);
            if matches!(c, '.' | '!' | '?' | ';' | ':') {
                let f = atual.trim().to_string();
                if f.chars().any(char::is_alphanumeric) {
                    fora.push(f);
                }
                atual.clear();
            }
        }
        // Fim de linha também fecha (item de lista sem ponto).
        let f = atual.trim().to_string();
        if f.chars().any(char::is_alphanumeric) {
            fora.push(f);
        }
        atual.clear();
    }
    fora
}

/// Um programa que fala: `{texto}` nos argumentos é trocado pela frase; sem
/// ele, a frase vai pelo stdin (é como o Piper lê).
pub struct ComandoExterno {
    pub programa: String,
    pub args: Vec<String>,
    em_andamento: Mutex<Option<std::process::Child>>,
}

impl ComandoExterno {
    pub fn novo(programa: impl Into<String>, args: Vec<String>) -> Self {
        Self { programa: programa.into(), args, em_andamento: Mutex::new(None) }
    }
}

impl Locutor for ComandoExterno {
    fn falar(&self, texto: &str) -> Result<(), String> {
        let pelo_stdin = !self.args.iter().any(|a| a.contains("{texto}"));
        let args: Vec<String> = self.args.iter().map(|a| a.replace("{texto}", texto)).collect();
        let mut cmd = Command::new(anotadinho_core::agente::executavel_para_spawn(&self.programa));
        cmd.args(&args).stdout(Stdio::null()).stderr(Stdio::null());
        cmd.stdin(if pelo_stdin { Stdio::piped() } else { Stdio::null() });
        anotadinho_vault::processo::com_path_do_usuario(&mut cmd);
        let mut filho = cmd.spawn().map_err(|e| format!("não consegui rodar {}: {e}", self.programa))?;
        if pelo_stdin {
            if let Some(mut entrada) = filho.stdin.take() {
                use std::io::Write;
                let _ = entrada.write_all(texto.as_bytes());
            }
        }
        *self.em_andamento.lock().unwrap() = Some(filho);
        // Espera sem segurar a trava: `parar` precisa conseguir matar.
        loop {
            let mut g = self.em_andamento.lock().unwrap();
            match g.as_mut() {
                None => return Ok(()),
                Some(f) => match f.try_wait() {
                    Ok(Some(st)) => {
                        *g = None;
                        return if st.success() { Ok(()) } else { Err(format!("{} terminou com {st}", self.programa)) };
                    }
                    Ok(None) => {}
                    Err(e) => return Err(e.to_string()),
                },
            }
            drop(g);
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }

    fn parar(&self) {
        if let Some(mut f) = self.em_andamento.lock().unwrap().take() {
            let _ = f.kill();
            let _ = f.wait();
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn frases_cortam_na_pontuacao_e_pulam_codigo() {
        let t = "# Resumo\nFiz duas coisas. A primeira: testar!\n```rust\nfn x() {}\n```\n- item **sem** ponto\n";
        assert_eq!(frases(t), ["Resumo", "Fiz duas coisas.", "A primeira:", "testar!", "item sem ponto"]);
        assert!(frases("```\nsó código\n```").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn comando_externo_recebe_a_frase_pelo_argumento_ou_stdin() {
        let dir = tempfile::tempdir().unwrap();
        let saida = dir.path().join("dito.txt");
        let arg = ComandoExterno::novo("sh", vec!["-c".into(), format!("printf '%s' \"$0\" > {}", saida.display()), "{texto}".into()]);
        arg.falar("olá").unwrap();
        assert_eq!(std::fs::read_to_string(&saida).unwrap(), "olá");
        let stdin = ComandoExterno::novo("sh", vec!["-c".into(), format!("cat > {}", saida.display())]);
        stdin.falar("pelo stdin").unwrap();
        assert_eq!(std::fs::read_to_string(&saida).unwrap(), "pelo stdin");
    }
}
