//! O que esta máquina guarda sobre a sincronização, em `.anotadinho/sync/`.
//!
//! A pasta fica FORA da sincronização (`sincronia::fora_da_sincronia`): ela
//! diz quem é esta máquina e com quem ela fala, e copiar isso pra outra
//! faria as duas se acharem a mesma.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anotadinho_core::sincronia::Manifesto;
use base64::Engine;
use serde::{Deserialize, Serialize};

pub const PASTA: &str = ".anotadinho/sync";

/// Esta cópia do vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dispositivo {
    pub id: String,
    pub nome: String,
}

/// Uma máquina pareada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Par {
    pub id: String,
    pub nome: String,
    /// O segredo combinado no pareamento, em base64.
    pub segredo: String,
    /// `ip:porta` onde ela atendeu da última vez.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endereco: Option<String>,
    /// Quando sincronizou pela última vez, `AAAA-MM-DD HH:MM`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ultima: Option<String>,
}

impl Par {
    pub fn segredo_bytes(&self) -> Vec<u8> {
        base64::engine::general_purpose::STANDARD.decode(&self.segredo).unwrap_or_default()
    }
}

/// O que a pessoa escolheu pra esta máquina.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// Atender e se anunciar na rede enquanto o app está aberto.
    #[serde(default)]
    pub ligado: bool,
    /// Sincronizar sozinho com os pares que estiverem por perto.
    #[serde(default)]
    pub automatico: bool,
}

/// O IP desta máquina na rede, pra mostrar a quem vai digitar o endereço.
///
/// `connect` em UDP não manda nada: só pede ao sistema a rota, e o endereço
/// de origem dela é o da interface que sai pra rede.
pub fn ip_local() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    s.connect(("192.0.2.1", 9)).ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_unspecified())
}

/// O estado de sincronização de um vault.
#[derive(Debug, Clone)]
pub struct Estado {
    raiz: PathBuf,
}

fn ler_json<T: for<'de> Deserialize<'de>>(caminho: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(caminho).ok()?).ok()
}

fn gravar_json<T: Serialize>(caminho: &Path, valor: &T) -> Result<(), String> {
    if let Some(pai) = caminho.parent() {
        std::fs::create_dir_all(pai).map_err(|e| format!("{}: {e}", pai.display()))?;
    }
    let tmp = caminho.with_extension("sync-tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(valor).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, caminho).map_err(|e| format!("{}: {e}", caminho.display()))
}

/// O nome da máquina, pelo que o sistema disser. `COMPUTERNAME` é o do
/// Windows; `/etc/hostname`, o do Linux.
pub fn nome_da_maquina() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "anotadinho".into())
}

impl Estado {
    pub fn do_vault(raiz: impl AsRef<Path>) -> Self {
        Self { raiz: raiz.as_ref().to_path_buf() }
    }

    pub fn raiz(&self) -> &Path {
        &self.raiz
    }

    /// A pasta, com um `.gitignore` que a esconde do git: o botão de
    /// commit do app faz `git add -A`, e sem isto o segredo dos pares iria
    /// pro remoto de um vault que não ignora `.anotadinho/`.
    fn pasta(&self) -> PathBuf {
        let p = self.raiz.join(PASTA);
        let ignorar = p.join(".gitignore");
        if !ignorar.exists() {
            let _ = std::fs::create_dir_all(&p);
            let _ = std::fs::write(&ignorar, "# Estado da sincronização desta máquina (segredos dos pares).\n*\n");
        }
        p
    }

    /// Quem é esta cópia; nasce na primeira vez.
    pub fn dispositivo(&self) -> Result<Dispositivo, String> {
        let arq = self.pasta().join("dispositivo.json");
        if let Some(d) = ler_json(&arq) {
            return Ok(d);
        }
        let d = Dispositivo { id: crate::cripto::hex(&crate::cripto::aleatorio::<12>()), nome: nome_da_maquina() };
        gravar_json(&arq, &d)?;
        Ok(d)
    }

    pub fn renomear(&self, nome: &str) -> Result<Dispositivo, String> {
        let nome = nome.trim();
        if nome.is_empty() {
            return Err("o nome não pode ser vazio".into());
        }
        let mut d = self.dispositivo()?;
        d.nome = nome.to_string();
        gravar_json(&self.pasta().join("dispositivo.json"), &d)?;
        Ok(d)
    }

    pub fn config(&self) -> Config {
        ler_json(&self.pasta().join("config.json")).unwrap_or_default()
    }

    pub fn gravar_config(&self, c: &Config) -> Result<(), String> {
        gravar_json(&self.pasta().join("config.json"), c)
    }

    pub fn pares(&self) -> Vec<Par> {
        ler_json(&self.pasta().join("pares.json")).unwrap_or_default()
    }

    pub fn gravar_pares(&self, pares: &[Par]) -> Result<(), String> {
        gravar_json(&self.pasta().join("pares.json"), &pares)
    }

    /// Acrescenta ou troca o par pelo id.
    pub fn guardar_par(&self, par: Par) -> Result<(), String> {
        let mut pares = self.pares();
        pares.retain(|p| p.id != par.id);
        pares.push(par);
        self.gravar_pares(&pares)
    }

    /// Mexe num par que já existe; sem ele, não faz nada.
    pub fn atualizar_par(&self, id: &str, f: impl FnOnce(&mut Par)) -> Result<(), String> {
        let mut pares = self.pares();
        if let Some(p) = pares.iter_mut().find(|p| p.id == id) {
            f(p);
            self.gravar_pares(&pares)?;
        }
        Ok(())
    }

    /// Esquece um par: some o segredo e a base dele.
    pub fn esquecer(&self, id: &str) -> Result<bool, String> {
        let mut pares = self.pares();
        let antes = pares.len();
        pares.retain(|p| p.id != id);
        self.gravar_pares(&pares)?;
        let _ = std::fs::remove_file(self.arquivo_da_base(id));
        self.limpar_objetos();
        Ok(pares.len() != antes)
    }

    fn arquivo_da_base(&self, par: &str) -> PathBuf {
        let limpo: String = par.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        self.pasta().join("base").join(format!("{limpo}.json"))
    }

    pub fn base(&self, par: &str) -> Manifesto {
        ler_json(&self.arquivo_da_base(par)).unwrap_or_default()
    }

    pub fn gravar_base(&self, par: &str, base: &Manifesto) -> Result<(), String> {
        gravar_json(&self.arquivo_da_base(par), base)
    }

    fn arquivo_do_objeto(&self, hash: &str) -> Option<PathBuf> {
        hash.chars().all(|c| c.is_ascii_hexdigit()).then(|| self.pasta().join("objetos").join(hash))
    }

    /// O conteúdo da base, pra mesclar. Só texto é guardado.
    pub fn objeto(&self, hash: &str) -> Option<Vec<u8>> {
        std::fs::read(self.arquivo_do_objeto(hash)?).ok()
    }

    /// Guarda o conteúdo dos textos da base, pra a próxima mescla ter a
    /// versão comum. Só o que ainda está no disco com o mesmo hash.
    pub fn guardar_textos(&self, base: &Manifesto) {
        use anotadinho_core::sincronia::{juncao, Juncao};
        for (caminho, hash) in base {
            if juncao(caminho) == Juncao::Nenhuma {
                continue;
            }
            let Some(destino) = self.arquivo_do_objeto(hash) else { continue };
            if destino.exists() {
                continue;
            }
            let Ok(bytes) = std::fs::read(self.raiz.join(caminho)) else { continue };
            if &crate::cripto::hash(&bytes) == hash {
                let _ = std::fs::create_dir_all(destino.parent().unwrap_or(&destino));
                let _ = std::fs::write(&destino, bytes);
            }
        }
        self.limpar_objetos();
    }

    /// Some com o que nenhuma base cita mais.
    pub fn limpar_objetos(&self) {
        let usados: std::collections::BTreeSet<String> =
            self.pares().iter().flat_map(|p| self.base(&p.id).into_values()).collect();
        let Ok(it) = std::fs::read_dir(self.pasta().join("objetos")) else { return };
        for e in it.flatten() {
            if !usados.contains(e.file_name().to_string_lossy().as_ref()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    /// Uma sincronização por vez neste vault: duas ao mesmo tempo (a daqui
    /// pra lá e a de lá pra cá) leriam o disco no meio da escrita da outra.
    pub fn travar(&self) -> Result<Trava, String> {
        let _ = std::fs::create_dir_all(self.pasta());
        let caminho = self.pasta().join(".sessao");
        let tentar = || std::fs::OpenOptions::new().write(true).create_new(true).open(&caminho);
        if tentar().is_err() {
            // Processo morto no meio não pode travar pra sempre.
            let velha = std::fs::metadata(&caminho)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| m.elapsed().ok())
                .is_some_and(|d| d > Duration::from_secs(600));
            if !velha {
                return Err("já há uma sincronização em andamento neste vault".into());
            }
            let _ = std::fs::remove_file(&caminho);
            tentar().map_err(|_| "já há uma sincronização em andamento neste vault".to_string())?;
        }
        Ok(Trava(caminho))
    }
}

/// Solta a sessão ao sair de escopo, inclusive no erro.
pub struct Trava(PathBuf);

impl Drop for Trava {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
