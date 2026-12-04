//! A voz do lado da janela (ciclo 549): gravar, transcrever e baixar o
//! modelo, por comandos. O microfone é gravado aqui, em Rust, e não no
//! webview: no WebKitGTK o getUserMedia é recusado calado sem tratar a
//! permissão pelo lado nativo, e assim a TUI e o CLI usam o mesmo código.

use std::sync::{Arc, Mutex};

use anotadinho_voz::{captura, modelos, transcricao, Config, Contexto, Destino, Ditado, Resultado};
use serde::Serialize;

#[derive(Default)]
struct Estado {
    gravador: Option<captura::Gravador>,
    /// (modelo, baixados, total)
    baixando: Option<(String, u64, Option<u64>)>,
    erro_do_download: Option<String>,
}

#[derive(Default, Clone)]
pub struct Voz(Arc<Mutex<Estado>>);

#[derive(Serialize)]
pub struct ModeloNaTela {
    nome: &'static str,
    megabytes: u32,
    descricao: &'static str,
    baixado: bool,
}

#[derive(Serialize)]
pub struct PainelVoz {
    config: Config,
    whisper: Option<String>,
    /// O que impede de ditar, numa frase; `None` = pronto.
    falta: Option<String>,
    modelos: Vec<ModeloNaTela>,
    microfones: Vec<String>,
    gravando: bool,
    segundos: f32,
    nivel: f32,
    baixando: Option<(String, u64, Option<u64>)>,
    erro_do_download: Option<String>,
}

fn ambiente() -> Result<(std::path::PathBuf, std::path::PathBuf, Config), String> {
    let (cfg, dados) = anotadinho_voz::config::pastas_do_sistema()?;
    let config = Config::ler(&cfg);
    Ok((cfg, dados, config))
}

impl Voz {
    fn painel(&self, com_microfones: bool) -> Result<PainelVoz, String> {
        let (_, dados, config) = ambiente()?;
        let whisper = transcricao::achar_whisper(config.executavel.as_deref());
        let g = self.0.lock().unwrap();
        Ok(PainelVoz {
            falta: anotadinho_voz::ditado::o_que_falta(&config, &dados, whisper.as_deref()),
            modelos: modelos::CATALOGO
                .iter()
                .map(|m| ModeloNaTela { nome: m.nome, megabytes: m.megabytes, descricao: m.descricao, baixado: modelos::caminho(m.nome, &dados).is_file() })
                .collect(),
            // Listar microfones acorda o sistema de som: só quando a tela de
            // configuração pede, não a cada consulta do nível.
            microfones: if com_microfones { captura::microfones().unwrap_or_default() } else { Vec::new() },
            gravando: g.gravador.is_some(),
            segundos: g.gravador.as_ref().map(|x| x.segundos()).unwrap_or(0.0),
            nivel: g.gravador.as_ref().map(|x| x.nivel()).unwrap_or(0.0),
            baixando: g.baixando.clone(),
            erro_do_download: g.erro_do_download.clone(),
            whisper,
            config,
        })
    }
}

#[tauri::command]
pub fn voz_painel(microfones: Option<bool>, voz: tauri::State<'_, Voz>) -> Result<PainelVoz, String> {
    voz.painel(microfones.unwrap_or(false))
}

#[tauri::command]
pub fn voz_configurar(config: Config, voz: tauri::State<'_, Voz>) -> Result<PainelVoz, String> {
    let (cfg, _, _) = ambiente()?;
    config.gravar(&cfg)?;
    voz.painel(true)
}

/// Começa a gravar. Recusa antes de abrir o microfone se não dá pra
/// transcrever depois: gravar meio minuto pra ouvir "falta o modelo" no fim
/// é o pior jeito de descobrir.
#[tauri::command]
pub fn voz_gravar(voz: tauri::State<'_, Voz>) -> Result<(), String> {
    let (_, dados, config) = ambiente()?;
    if let Some(falta) = anotadinho_voz::ditado::o_que_falta(&config, &dados, transcricao::achar_whisper(config.executavel.as_deref()).as_deref()) {
        return Err(falta);
    }
    let mut g = voz.0.lock().unwrap();
    if g.gravador.is_none() {
        g.gravador = Some(captura::gravar(config.microfone.as_deref())?);
    }
    Ok(())
}

#[tauri::command]
pub fn voz_cancelar(voz: tauri::State<'_, Voz>) {
    if let Some(g) = voz.0.lock().unwrap().gravador.take() {
        let _ = g.parar();
    }
}

/// Para de gravar e transcreve, fora da thread da janela (o whisper leva
/// segundos). `destino`: "editor" ou "conversa".
#[tauri::command]
pub async fn voz_parar(destino: String, projeto: Option<String>, voz: tauri::State<'_, Voz>) -> Result<Resultado, String> {
    let gravador = voz.0.lock().unwrap().gravador.take().ok_or_else(|| "não estava gravando".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let audio = gravador.parar()?;
        let (_, dados, config) = ambiente()?;
        let d = Ditado::da_config(&config, &dados, transcricao::achar_whisper(config.executavel.as_deref()))?;
        let mut ctx = Contexto::para(if destino == "editor" { Destino::Editor } else { Destino::Conversa });
        ctx.projeto = projeto;
        d.processar(&audio, &ctx)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Baixa um modelo em fundo; o progresso aparece no painel.
#[tauri::command]
pub fn voz_baixar(modelo: String, voz: tauri::State<'_, Voz>) -> Result<(), String> {
    let (_, dados, _) = ambiente()?;
    {
        let mut g = voz.0.lock().unwrap();
        if g.baixando.is_some() {
            return Err("já há um modelo baixando".into());
        }
        g.baixando = Some((modelo.clone(), 0, None));
        g.erro_do_download = None;
    }
    let estado = voz.inner().clone();
    std::thread::spawn(move || {
        let r = modelos::baixar(&modelo, &dados, |b, t| {
            if let Some(x) = estado.0.lock().unwrap().baixando.as_mut() {
                x.1 = b;
                x.2 = t;
            }
        });
        let mut g = estado.0.lock().unwrap();
        g.baixando = None;
        g.erro_do_download = r.err();
    });
    Ok(())
}
