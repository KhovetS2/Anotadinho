//! A sincronização na rede local, do lado da janela (ciclo 541).
//!
//! O app guarda um serviço por vault aberto: o servidor que atende os
//! pares, o farol que anuncia e o ouvinte que vê quem está por perto. Ele
//! nasce quando a tela pergunta e a configuração do vault diz "ligado" — é
//! o que faz a sincronização voltar sozinha ao reabrir o app.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anotadinho_sync::{descoberta, Config, Dispositivo, Estado, Farol, Ouvinte, Relatorio, Servidor};
use serde::Serialize;

struct Servico {
    servidor: Servidor,
    _farol: Option<Farol>,
    ouvinte: Option<Ouvinte>,
    ultimos: Vec<Relatorio>,
    erro: Option<String>,
    sincronizando: bool,
}

#[derive(Default, Clone)]
pub struct Servicos(Arc<Mutex<HashMap<String, Servico>>>);

#[derive(Serialize)]
pub struct ParNaTela {
    id: String,
    nome: String,
    endereco: Option<String>,
    ultima: Option<String>,
    /// Se anunciou há pouco.
    perto: bool,
}

#[derive(Serialize)]
pub struct VistoNaTela {
    id: String,
    nome: String,
    endereco: String,
    pareado: bool,
}

#[derive(Serialize)]
pub struct Painel {
    config: Config,
    eu: Dispositivo,
    /// `None` com o serviço desligado.
    porta: Option<u16>,
    ip: Option<String>,
    convite: Option<(String, u64)>,
    pares: Vec<ParNaTela>,
    vistos: Vec<VistoNaTela>,
    ultimos: Vec<Relatorio>,
    erro: Option<String>,
    sincronizando: bool,
    /// Sincronizações vindas de fora: a tela relê quando muda.
    atendidas: u64,
}

fn agora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

impl Servicos {
    fn ligar(&self, vault: &str) -> Result<(), String> {
        let mut g = self.0.lock().unwrap();
        if g.contains_key(vault) {
            return Ok(());
        }
        let eu = Estado::do_vault(vault).dispositivo()?;
        let servidor = Servidor::iniciar(vault.into(), anotadinho_sync::PORTA)?;
        // Sem anúncio ou sem ouvido (porta de descoberta tomada, rede
        // sem broadcast), ainda dá pra parear e sincronizar pelo endereço.
        let farol = Farol::acender(eu.id.clone(), eu.nome.clone(), servidor.porta).ok();
        let ouvinte = Ouvinte::escutar(eu.id).ok();
        g.insert(vault.to_string(), Servico { servidor, _farol: farol, ouvinte, ultimos: Vec::new(), erro: None, sincronizando: false });
        drop(g);
        self.vigiar(vault.to_string());
        Ok(())
    }

    fn desligar(&self, vault: &str) {
        self.0.lock().unwrap().remove(vault);
    }

    /// O laço automático: enquanto o serviço existir, de tempos em tempos
    /// sincroniza com os pares que anunciaram há pouco. Só com quem está
    /// por perto: chamar par desligado é esperar o tempo de conexão à toa.
    fn vigiar(&self, vault: String) {
        let eu = self.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(45));
            let alvos: Vec<String> = {
                let g = eu.0.lock().unwrap();
                let Some(s) = g.get(&vault) else { return };
                let estado = Estado::do_vault(&vault);
                if !estado.config().automatico || s.sincronizando {
                    continue;
                }
                let vistos = s.ouvinte.as_ref().map(|o| o.vistos()).unwrap_or_default();
                let _ = descoberta::atualizar_pares(&estado, &vistos);
                estado.pares().into_iter().filter(|p| vistos.iter().any(|v| v.id == p.id)).map(|p| p.id).collect()
            };
            if !alvos.is_empty() {
                eu.sincronizar(&vault, &alvos);
            }
        });
    }

    fn sincronizar(&self, vault: &str, alvos: &[String]) -> Vec<Result<Relatorio, String>> {
        let porta = {
            let mut g = self.0.lock().unwrap();
            match g.get_mut(vault) {
                Some(s) => {
                    s.sincronizando = true;
                    s.servidor.porta
                }
                None => 0,
            }
        };
        let quando = agora();
        let rs: Vec<Result<Relatorio, String>> = alvos
            .iter()
            .map(|a| anotadinho_sync::sincronizar(std::path::Path::new(vault), a, None, porta, &quando).map_err(|e| format!("{a}: {e}")))
            .collect();
        if let Some(s) = self.0.lock().unwrap().get_mut(vault) {
            s.sincronizando = false;
            s.ultimos = rs.iter().filter_map(|r| r.as_ref().ok().cloned()).collect();
            s.erro = rs.iter().filter_map(|r| r.as_ref().err().cloned()).reduce(|a, b| format!("{a} · {b}"));
        }
        rs
    }

    fn painel(&self, vault: &str) -> Result<Painel, String> {
        let estado = Estado::do_vault(vault);
        let config = estado.config();
        if config.ligado {
            self.ligar(vault)?;
        }
        let g = self.0.lock().unwrap();
        let s = g.get(vault);
        let vistos = s.and_then(|s| s.ouvinte.as_ref()).map(|o| o.vistos()).unwrap_or_default();
        let _ = descoberta::atualizar_pares(&estado, &vistos);
        let pares = estado.pares();
        Ok(Painel {
            eu: estado.dispositivo()?,
            porta: s.map(|s| s.servidor.porta),
            ip: anotadinho_sync::ip_local().map(|i| i.to_string()),
            convite: s.and_then(|s| s.servidor.convite()),
            vistos: vistos
                .iter()
                .map(|v| VistoNaTela { id: v.id.clone(), nome: v.nome.clone(), endereco: v.endereco.clone(), pareado: pares.iter().any(|p| p.id == v.id) })
                .collect(),
            pares: pares
                .into_iter()
                .map(|p| ParNaTela { perto: vistos.iter().any(|v| v.id == p.id), id: p.id, nome: p.nome, endereco: p.endereco, ultima: p.ultima })
                .collect(),
            ultimos: s.map(|s| s.ultimos.clone()).unwrap_or_default(),
            erro: s.and_then(|s| s.erro.clone()),
            sincronizando: s.is_some_and(|s| s.sincronizando),
            atendidas: s.map(|s| s.servidor.atendidas.load(Ordering::Relaxed)).unwrap_or(0),
            config,
        })
    }
}

#[tauri::command]
pub fn sync_painel(vault_path: String, servicos: tauri::State<'_, Servicos>) -> Result<Painel, String> {
    servicos.painel(&vault_path)
}

#[tauri::command]
pub fn sync_configurar(vault_path: String, ligado: bool, automatico: bool, servicos: tauri::State<'_, Servicos>) -> Result<Painel, String> {
    let estado = Estado::do_vault(&vault_path);
    estado.gravar_config(&Config { ligado, automatico })?;
    if !ligado {
        servicos.desligar(&vault_path);
    }
    servicos.painel(&vault_path)
}

/// Abre um convite. Desligado, liga: quem vai parear precisa achar esta
/// máquina atendendo.
#[tauri::command]
pub fn sync_convidar(vault_path: String, servicos: tauri::State<'_, Servicos>) -> Result<String, String> {
    let estado = Estado::do_vault(&vault_path);
    let mut c = estado.config();
    if !c.ligado {
        c.ligado = true;
        estado.gravar_config(&c)?;
    }
    servicos.ligar(&vault_path)?;
    let g = servicos.0.lock().unwrap();
    Ok(g.get(&vault_path).map(|s| s.servidor.convidar()).unwrap_or_default())
}

#[tauri::command]
pub fn sync_cancelar_convite(vault_path: String, servicos: tauri::State<'_, Servicos>) {
    if let Some(s) = servicos.0.lock().unwrap().get(&vault_path) {
        s.servidor.cancelar_convite();
    }
}

#[tauri::command]
pub async fn sync_parear(vault_path: String, endereco: String, codigo: String, servicos: tauri::State<'_, Servicos>) -> Result<String, String> {
    let porta = servicos.0.lock().unwrap().get(&vault_path).map(|s| s.servidor.porta).unwrap_or(0);
    // Sem porta, o padrão: o outro lado digitou só o IP.
    let endereco = if endereco.contains(':') { endereco } else { format!("{}:{}", endereco.trim(), anotadinho_sync::PORTA) };
    tauri::async_runtime::spawn_blocking(move || anotadinho_sync::parear(std::path::Path::new(&vault_path), endereco.trim(), &codigo, porta).map(|p| p.nome))
        .await
        .map_err(|e| e.to_string())?
}

/// Sincroniza agora com um par, ou com todos. Rede e disco fora da thread
/// da janela: um par que não responde segura 5 segundos.
#[tauri::command]
pub async fn sync_agora(vault_path: String, par: Option<String>, servicos: tauri::State<'_, Servicos>) -> Result<Vec<Relatorio>, String> {
    let servicos = servicos.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let alvos: Vec<String> = match par {
            Some(p) => vec![p],
            None => Estado::do_vault(&vault_path).pares().into_iter().map(|p| p.id).collect(),
        };
        if alvos.is_empty() {
            return Err("nenhuma máquina pareada".to_string());
        }
        let rs = servicos.sincronizar(&vault_path, &alvos);
        let erros: Vec<String> = rs.iter().filter_map(|r| r.as_ref().err().cloned()).collect();
        let ok: Vec<Relatorio> = rs.into_iter().filter_map(Result::ok).collect();
        if ok.is_empty() {
            return Err(erros.join(" · "));
        }
        Ok(ok)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn sync_esquecer(vault_path: String, par: String) -> Result<bool, String> {
    Estado::do_vault(&vault_path).esquecer(&par)
}

/// Troca o nome que os outros veem. O anúncio leva o nome, então o serviço
/// religa pra anunciar o novo.
#[tauri::command]
pub fn sync_renomear(vault_path: String, nome: String, servicos: tauri::State<'_, Servicos>) -> Result<Painel, String> {
    Estado::do_vault(&vault_path).renomear(&nome)?;
    servicos.desligar(&vault_path);
    servicos.painel(&vault_path)
}
