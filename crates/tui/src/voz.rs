//! O ditado na TUI (ciclo 550): "Voz: ditar" começa a gravar, a segunda vez
//! para e transcreve. A transcrição roda numa thread — o whisper leva
//! segundos —, e o laço colhe o resultado em `colher`, como colhe a
//! sincronização (ciclo 547).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use anotadinho_voz::{captura, modelos, transcricao, Acao, Audio, Config, Contexto, Destino, Ditado};

/// A costura do pty: com esta variável, "parar" lê este WAV em vez do
/// microfone, e "começar" não abre microfone nenhum. Existe porque a TUI
/// se valida num pseudoterminal (AGENTS.md), e lá não há microfone — sem
/// ela, o caminho inteiro depois da gravação ficaria sem teste de verdade.
const VAR_DO_WAV: &str = "ANOTADINHO_VOZ_WAV";

enum Fonte {
    Microfone(captura::Gravador),
    Arquivo(String),
}

struct Gravando {
    fonte: Fonte,
    desde: Instant,
    destino: Destino,
}

static GRAVANDO: Mutex<Option<Gravando>> = Mutex::new(None);
static OCUPADO: AtomicBool = AtomicBool::new(false);
static PRONTO: Mutex<Option<Pronto>> = Mutex::new(None);

/// O que terminou em fundo.
pub enum Pronto {
    /// Texto pra entrar onde a pessoa estava quando parou.
    Texto { texto: String, destino: Destino },
    Aviso(String),
}

fn ambiente() -> Result<(std::path::PathBuf, std::path::PathBuf, Config), String> {
    let (cfg, dados) = anotadinho_voz::config::pastas_do_sistema()?;
    let config = Config::ler(&cfg);
    Ok((cfg, dados, config))
}

fn em_fundo(f: impl FnOnce() -> Pronto + Send + 'static) -> bool {
    if OCUPADO.swap(true, Ordering::SeqCst) {
        return false;
    }
    std::thread::spawn(move || {
        let r = f();
        *PRONTO.lock().unwrap() = Some(r);
        OCUPADO.store(false, Ordering::SeqCst);
    });
    true
}

pub fn colher() -> Option<Pronto> {
    PRONTO.lock().unwrap().take()
}

pub fn gravando() -> bool {
    GRAVANDO.lock().unwrap().is_some()
}

/// A linha do aviso enquanto grava: segundos e volume.
pub fn situacao() -> Option<String> {
    let g = GRAVANDO.lock().unwrap();
    let g = g.as_ref()?;
    let (segundos, nivel) = match &g.fonte {
        Fonte::Microfone(m) => (m.segundos(), m.nivel()),
        Fonte::Arquivo(_) => (g.desde.elapsed().as_secs_f32(), 0.0),
    };
    // Volume em cinco degraus: o RMS de fala fica entre 0,02 e 0,3.
    let degraus = ((nivel * 20.0).sqrt() * 5.0 / 2.0).round().clamp(0.0, 5.0) as usize;
    Some(format!("● gravando {segundos:.0} s  {}{}  — Voz: ditar de novo pra parar", "▮".repeat(degraus), "▯".repeat(5 - degraus)))
}

/// Começa ou para. Devolve o aviso.
pub fn alternar(destino: Destino) -> Result<String, String> {
    let em_curso = GRAVANDO.lock().unwrap().take();
    match em_curso {
        None => comecar(destino),
        Some(g) => parar(g),
    }
}

fn comecar(destino: Destino) -> Result<String, String> {
    if OCUPADO.load(Ordering::SeqCst) {
        return Err("ainda estou transcrevendo a fala anterior".into());
    }
    let (_, dados, config) = ambiente()?;
    // Confere ANTES de gravar: descobrir que falta o whisper depois de
    // falar um parágrafo é perder o parágrafo.
    if let Some(falta) = anotadinho_voz::ditado::o_que_falta(&config, &dados, transcricao::achar_whisper(config.executavel.as_deref()).as_deref()) {
        return Err(falta);
    }
    let fonte = match std::env::var(VAR_DO_WAV).ok().filter(|v| !v.is_empty()) {
        Some(wav) => Fonte::Arquivo(wav),
        None => Fonte::Microfone(captura::gravar(config.microfone.as_deref())?),
    };
    *GRAVANDO.lock().unwrap() = Some(Gravando { fonte, desde: Instant::now(), destino });
    Ok(situacao().unwrap_or_default())
}

fn parar(g: Gravando) -> Result<String, String> {
    let audio = match g.fonte {
        Fonte::Microfone(m) => m.parar()?,
        Fonte::Arquivo(wav) => Audio::ler_wav(&std::fs::read(&wav).map_err(|e| format!("{wav}: {e}"))?)?,
    };
    let (destino, segundos) = (g.destino, audio.segundos());
    let comecou = em_fundo(move || match transcrever(&audio, destino) {
        Ok(p) => p,
        Err(e) => Pronto::Aviso(e),
    });
    if comecou { Ok(format!("transcrevendo {segundos:.0} s de fala…")) } else { Err("ainda estou transcrevendo a fala anterior".into()) }
}

fn transcrever(audio: &Audio, destino: Destino) -> Result<Pronto, String> {
    let (_, dados, config) = ambiente()?;
    let d = Ditado::da_config(&config, &dados, transcricao::achar_whisper(config.executavel.as_deref()))?;
    let r = d.processar(audio, &Contexto::para(destino))?;
    // Com o intérprete direto sai uma ação só, com o texto. As outras (de
    // um LLM configurado) ainda não se executam aqui: mostrar o que ele
    // decidiu já serve pra afinar o modelo.
    match r.acoes.as_slice() {
        [Acao::Inserir { markdown }] => Ok(Pronto::Texto { texto: markdown.clone(), destino }),
        [Acao::Perguntar { prompt }] => Ok(Pronto::Texto { texto: prompt.clone(), destino }),
        [] => Ok(Pronto::Aviso(format!("ouvi \"{}\", mas o intérprete não decidiu nada", r.texto))),
        outras => Ok(Pronto::Aviso(format!(
            "o intérprete decidiu (ainda não executo): {}",
            outras.iter().filter_map(|a| serde_json::to_string(a).ok()).collect::<Vec<_>>().join(" ")
        ))),
    }
}

/// O que está pronto e o que falta, numa linha (o `voz estado` do CLI).
pub fn estado() -> String {
    let (_, dados, config) = match ambiente() {
        Ok(x) => x,
        Err(e) => return e,
    };
    let whisper = transcricao::achar_whisper(config.executavel.as_deref());
    match anotadinho_voz::ditado::o_que_falta(&config, &dados, whisper.as_deref()) {
        Some(f) => f,
        None => format!(
            "pronto pra ditar: {} · modelo {} · idioma {}",
            whisper.unwrap_or_default(),
            config.modelo,
            config.idioma
        ),
    }
}

/// Baixa o modelo configurado em fundo; o progresso aparece na `situacao`
/// do download.
pub fn baixar() -> Result<String, String> {
    let (_, dados, config) = ambiente()?;
    let m = modelos::do_catalogo(&config.modelo).ok_or_else(|| format!("o modelo {} não é do catálogo: baixe à mão", config.modelo))?;
    if modelos::caminho(m.nome, &dados).is_file() {
        return Ok(format!("o modelo {} já está baixado", m.nome));
    }
    let nome = m.nome;
    let comecou = em_fundo(move || match modelos::baixar(nome, &dados, |b, t| *BAIXADO.lock().unwrap() = Some((b, t))) {
        Ok(p) => {
            *BAIXADO.lock().unwrap() = None;
            Pronto::Aviso(format!("modelo baixado: {}", p.display()))
        }
        Err(e) => {
            *BAIXADO.lock().unwrap() = None;
            Pronto::Aviso(e)
        }
    });
    if comecou { Ok(format!("baixando o modelo {nome} ({} MB)…", m.megabytes)) } else { Err("já há uma operação de voz em andamento".into()) }
}

static BAIXADO: Mutex<Option<(u64, Option<u64>)>> = Mutex::new(None);

/// O progresso do download, pro aviso.
pub fn progresso_do_download() -> Option<String> {
    let (b, t) = (*BAIXADO.lock().unwrap())?;
    Some(match t {
        Some(t) => format!("baixando o modelo: {} de {} MB", b / 1_000_000, t / 1_000_000),
        None => format!("baixando o modelo: {} MB", b / 1_000_000),
    })
}
