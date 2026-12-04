//! `anotadinho-cli voz` (ciclo 548): microfone, modelos e ditado pelo
//! terminal. É também o jeito de conferir a instalação (`voz estado`) antes
//! de procurar defeito na janela.

use std::io::BufRead;
use std::time::Duration;

use anotadinho_voz::{captura, modelos, transcricao, Audio, Config, Contexto, Destino, Ditado};
use clap::Subcommand;

#[derive(Subcommand)]
pub(crate) enum VozCommand {
    /// O que está pronto e o que falta (whisper, modelo, microfone).
    Estado,
    /// Os modelos que dá pra baixar.
    Modelos,
    /// Baixa um modelo (padrão: o configurado).
    Baixar { modelo: Option<String> },
    /// Os microfones do sistema.
    Microfones,
    /// Muda a configuração (o que não for dado fica como está).
    Configurar {
        /// Caminho ou nome do whisper-cli; "" volta a procurar sozinho.
        #[arg(long)]
        executavel: Option<String>,
        /// Nome do catálogo ou caminho de um .bin.
        #[arg(long)]
        modelo: Option<String>,
        /// pt, en… ou auto.
        #[arg(long)]
        idioma: Option<String>,
        /// Nome do microfone; "" volta ao padrão.
        #[arg(long)]
        microfone: Option<String>,
        /// LLM pequeno que interpreta a fala (`http://127.0.0.1:8080/v1`); "" desliga.
        #[arg(long)]
        interprete: Option<String>,
        /// O nome do modelo nesse servidor.
        #[arg(long)]
        interprete_modelo: Option<String>,
    },
    /// Grava do microfone pra um WAV (até Enter, ou `--segundos`).
    Gravar {
        arquivo: String,
        #[arg(long)]
        segundos: Option<u64>,
    },
    /// Transcreve um WAV.
    Transcrever { arquivo: String },
    /// Grava, transcreve e interpreta: imprime o texto e as ações.
    Ditar {
        /// Ler de um WAV em vez do microfone.
        #[arg(long)]
        arquivo: Option<String>,
        #[arg(long)]
        segundos: Option<u64>,
        /// A fala vai pra conversa (pergunta) em vez do editor (texto).
        #[arg(long)]
        conversa: bool,
        #[arg(long)]
        projeto: Option<String>,
    },
}

fn ambiente() -> Result<(std::path::PathBuf, std::path::PathBuf, Config), String> {
    let (cfg, dados) = anotadinho_voz::config::pastas_do_sistema()?;
    let config = Config::ler(&cfg);
    Ok((cfg, dados, config))
}

/// Grava até Enter (ou o tempo dado), mostrando o volume.
fn gravar(config: &Config, segundos: Option<u64>) -> Result<Audio, String> {
    let g = captura::gravar(config.microfone.as_deref())?;
    match segundos {
        Some(s) => {
            eprintln!("gravando por {s} s…");
            std::thread::sleep(Duration::from_secs(s));
        }
        None => {
            eprintln!("gravando — Enter para parar");
            let _ = std::io::stdin().lock().lines().next();
        }
    }
    let a = g.parar()?;
    eprintln!("{:.1} s gravados (volume {:.0}%)", a.segundos(), a.nivel() * 100.0);
    Ok(a)
}

fn ler_wav(arquivo: &str) -> Result<Audio, String> {
    Audio::ler_wav(&std::fs::read(arquivo).map_err(|e| format!("{arquivo}: {e}"))?)
}

pub(crate) fn rodar(json: bool, acao: VozCommand) -> Result<(), String> {
    let (pasta_cfg, dados, config) = ambiente()?;
    match acao {
        VozCommand::Estado => {
            let whisper = transcricao::achar_whisper(config.executavel.as_deref());
            let modelo = modelos::caminho(&config.modelo, &dados);
            let mics = captura::microfones();
            if json {
                return crate::print_json(&serde_json::json!({
                    "whisper": whisper,
                    "modelo": modelo,
                    "modelo_baixado": modelo.is_file(),
                    "idioma": config.idioma,
                    "interprete": config.interprete,
                    "microfones": mics.as_ref().ok(),
                    "falta": anotadinho_voz::ditado::o_que_falta(&config, &dados, whisper.as_deref()),
                    "config": Config::arquivo(&pasta_cfg),
                }));
            }
            println!("whisper:     {}", whisper.as_deref().unwrap_or("não encontrado"));
            println!("modelo:      {} ({})", modelo.display(), if modelo.is_file() { "baixado" } else { "não baixado" });
            println!("idioma:      {}", config.idioma);
            println!(
                "intérprete:  {}",
                config.interprete.as_ref().map(|l| format!("{} {}", l.url, l.modelo)).unwrap_or_else(|| "nenhum (a fala vai como veio)".into())
            );
            match mics {
                Ok(m) if m.is_empty() => println!("microfones:  nenhum"),
                Ok(m) => println!("microfones:  {}", m.join(" · ")),
                Err(e) => println!("microfones:  {e}"),
            }
            println!("config:      {}", Config::arquivo(&pasta_cfg).display());
            match anotadinho_voz::ditado::o_que_falta(&config, &dados, whisper.as_deref()) {
                Some(f) => println!("\nfalta: {f}"),
                None => println!("\npronto pra ditar"),
            }
        }
        VozCommand::Modelos => {
            if json {
                return crate::print_json(&modelos::CATALOGO);
            }
            for m in modelos::CATALOGO {
                let baixado = modelos::caminho(m.nome, &dados).is_file();
                let marca = if m.nome == config.modelo { "*" } else { " " };
                println!("{marca} {:<22} {:>4} MB  {}{}", m.nome, m.megabytes, m.descricao, if baixado { "  [baixado]" } else { "" });
            }
        }
        VozCommand::Baixar { modelo } => {
            let nome = modelo.unwrap_or(config.modelo.clone());
            let mut ultimo = 0u64;
            let destino = modelos::baixar(&nome, &dados, |b, t| {
                // Uma linha a cada ~10 MB, sem inundar o terminal.
                if b - ultimo >= 10_000_000 || Some(b) == t {
                    ultimo = b;
                    match t {
                        Some(t) => eprintln!("{} de {} MB", b / 1_000_000, t / 1_000_000),
                        None => eprintln!("{} MB", b / 1_000_000),
                    }
                }
            })?;
            println!("baixado: {}", destino.display());
        }
        VozCommand::Microfones => {
            for m in captura::microfones()? {
                println!("{m}");
            }
        }
        VozCommand::Configurar { executavel, modelo, idioma, microfone, interprete, interprete_modelo } => {
            let mut c = config;
            let vazio_e_none = |s: String| Some(s).filter(|s| !s.trim().is_empty());
            if let Some(e) = executavel {
                c.executavel = vazio_e_none(e);
            }
            if let Some(m) = modelo {
                c.modelo = m;
            }
            if let Some(i) = idioma {
                c.idioma = i;
            }
            if let Some(m) = microfone {
                c.microfone = vazio_e_none(m);
            }
            if let Some(url) = interprete {
                c.interprete = vazio_e_none(url).map(|url| anotadinho_voz::interprete::LlmLocal { url, modelo: String::new() });
            }
            if let (Some(m), Some(l)) = (interprete_modelo, c.interprete.as_mut()) {
                l.modelo = m;
            }
            c.gravar(&pasta_cfg)?;
            println!("gravado em {}", Config::arquivo(&pasta_cfg).display());
        }
        VozCommand::Gravar { arquivo, segundos } => {
            let a = gravar(&config, segundos)?;
            std::fs::write(&arquivo, a.na_taxa(anotadinho_voz::audio::TAXA_DO_WHISPER).wav()).map_err(|e| format!("{arquivo}: {e}"))?;
            println!("{arquivo}");
        }
        VozCommand::Transcrever { arquivo } => {
            let d = Ditado::da_config(&config, &dados, transcricao::achar_whisper(config.executavel.as_deref()))?;
            println!("{}", d.transcritor.transcrever(&ler_wav(&arquivo)?, &config.idioma)?);
        }
        VozCommand::Ditar { arquivo, segundos, conversa, projeto } => {
            let d = Ditado::da_config(&config, &dados, transcricao::achar_whisper(config.executavel.as_deref()))?;
            let audio = match arquivo {
                Some(a) => ler_wav(&a)?,
                None => gravar(&config, segundos)?,
            };
            let mut ctx = Contexto::para(if conversa { Destino::Conversa } else { Destino::Editor });
            ctx.projeto = projeto;
            let r = d.processar(&audio, &ctx)?;
            if json {
                return crate::print_json(&r);
            }
            println!("{}", r.texto);
            eprintln!("({})", r.por);
            for a in &r.acoes {
                println!("{}", serde_json::to_string(a).map_err(|e| e.to_string())?);
            }
        }
    }
    Ok(())
}
