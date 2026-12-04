//! O microfone, pelo `cpal`.
//!
//! O `cpal::Stream` não é `Send` em todo sistema, e a janela guarda a
//! gravação num estado compartilhado entre threads. Então o stream vive
//! numa thread só dele, do começo ao fim, e o `Gravador` que sai daqui só
//! tem o botão de parar e o buffer — esses, sim, atravessam threads.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::audio::Audio;

/// Uma gravação em andamento.
pub struct Gravador {
    parar: Arc<AtomicBool>,
    buffer: Arc<Mutex<Vec<f32>>>,
    /// O volume do último pedaço, pra a tela mostrar que está ouvindo.
    nivel: Arc<Mutex<f32>>,
    taxa: u32,
    canais: u16,
    fio: Option<std::thread::JoinHandle<()>>,
    erro: Arc<Mutex<Option<String>>>,
}

/// Os microfones que o sistema oferece, pelo nome.
pub fn microfones() -> Result<Vec<String>, String> {
    let host = cpal::default_host();
    let it = host.input_devices().map_err(|e| format!("não consegui listar os microfones: {e}"))?;
    Ok(it.filter_map(|d| d.name().ok()).collect())
}

fn dispositivo(nome: Option<&str>) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    match nome.filter(|n| !n.trim().is_empty()) {
        Some(n) => host
            .input_devices()
            .map_err(|e| e.to_string())?
            .find(|d| d.name().is_ok_and(|x| x == n))
            .ok_or_else(|| format!("o microfone \"{n}\" não está ligado")),
        None => host.default_input_device().ok_or_else(|| {
            "nenhum microfone encontrado (no WSL, o som chega pela WSLg: instale alsa-plugins-pulseaudio)".to_string()
        }),
    }
}

/// Começa a gravar. `nome`: o microfone; `None`, o padrão do sistema.
pub fn gravar(nome: Option<&str>) -> Result<Gravador, String> {
    let disp = dispositivo(nome)?;
    let config = disp.default_input_config().map_err(|e| format!("o microfone não aceitou gravar: {e}"))?;
    let (taxa, canais, formato) = (config.sample_rate().0, config.channels(), config.sample_format());
    let parar = Arc::new(AtomicBool::new(false));
    let buffer = Arc::new(Mutex::new(Vec::<f32>::new()));
    let nivel = Arc::new(Mutex::new(0.0f32));
    let erro = Arc::new(Mutex::new(None::<String>));
    // O "começou" volta pela thread: erro ao montar o stream tem que
    // chegar a quem chamou, e não sumir dentro da thread.
    let (pronto_tx, pronto_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let (p, b, nv, er) = (parar.clone(), buffer.clone(), nivel.clone(), erro.clone());
    let fio = std::thread::spawn(move || {
        let cfg: cpal::StreamConfig = config.into();
        let guardar = {
            let (b, nv) = (b.clone(), nv.clone());
            move |dados: &[f32]| {
                *nv.lock().unwrap() = crate::audio::nivel(dados);
                b.lock().unwrap().extend_from_slice(dados);
            }
        };
        let ao_erro = {
            let er = er.clone();
            move |e: cpal::StreamError| *er.lock().unwrap() = Some(e.to_string())
        };
        let stream = match formato {
            cpal::SampleFormat::F32 => disp.build_input_stream(&cfg, move |d: &[f32], _: &_| guardar(d), ao_erro, None),
            cpal::SampleFormat::I16 => disp.build_input_stream(
                &cfg,
                move |d: &[i16], _: &_| guardar(&d.iter().map(|x| *x as f32 / 32768.0).collect::<Vec<_>>()),
                ao_erro,
                None,
            ),
            cpal::SampleFormat::U16 => disp.build_input_stream(
                &cfg,
                move |d: &[u16], _: &_| guardar(&d.iter().map(|x| (*x as f32 - 32768.0) / 32768.0).collect::<Vec<_>>()),
                ao_erro,
                None,
            ),
            outro => {
                let _ = pronto_tx.send(Err(format!("formato de amostra que não sei gravar: {outro:?}")));
                return;
            }
        };
        let stream = match stream.map_err(|e| e.to_string()).and_then(|s| s.play().map(|_| s).map_err(|e| e.to_string())) {
            Ok(s) => s,
            Err(e) => {
                // No WSL o ALSA cai no PipeWire, que lá não roda: o som da
                // WSLg é PulseAudio, e o caminho até ele é um plugin.
                let dica = if e.contains("ALSA") { " — no WSL, instale alsa-plugins-pulseaudio (o som da WSLg é PulseAudio)" } else { "" };
                let _ = pronto_tx.send(Err(format!("não consegui abrir o microfone: {e}{dica}")));
                return;
            }
        };
        let _ = pronto_tx.send(Ok(()));
        while !p.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(30));
        }
        drop(stream);
    });
    match pronto_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(Gravador { parar, buffer, nivel, taxa, canais, fio: Some(fio), erro }),
        Ok(Err(e)) => Err(e),
        Err(_) => {
            parar.store(true, Ordering::Relaxed);
            Err("o microfone não respondeu em 5 segundos".into())
        }
    }
}

impl Gravador {
    /// O volume agora, de 0 a 1.
    pub fn nivel(&self) -> f32 {
        *self.nivel.lock().unwrap()
    }

    pub fn segundos(&self) -> f32 {
        let n = self.buffer.lock().unwrap().len();
        n as f32 / (self.taxa as f32 * self.canais.max(1) as f32)
    }

    /// Para e devolve o que gravou, mono, na taxa do microfone.
    pub fn parar(mut self) -> Result<Audio, String> {
        self.parar.store(true, Ordering::Relaxed);
        if let Some(f) = self.fio.take() {
            let _ = f.join();
        }
        if let Some(e) = self.erro.lock().unwrap().take() {
            return Err(format!("o microfone falhou no meio: {e}"));
        }
        let dados = std::mem::take(&mut *self.buffer.lock().unwrap());
        Ok(Audio::de_intercalado(&dados, self.canais, self.taxa))
    }
}

impl Drop for Gravador {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}
