//! A sincronização na rede local, do lado da TUI (ciclo 542).
//!
//! O serviço (servidor + anúncio) vive enquanto o vault estiver aberto e a
//! configuração disser "ligado" — a mesma de `.anotadinho/sync/config.json`
//! que a janela usa, então ligar num lado vale pros dois.
//!
//! Rede e disco rodam numa thread (ciclo 547): um par que não responde
//! segura até 5 segundos por tentativa, e a TUI congelava junto. O laço
//! colhe o resultado em `colher`, como colhe o agente de uma conversa.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use anotadinho_sync::{descoberta, Config, Estado, Farol, Ouvinte, Servidor};

struct Servico {
    vault: String,
    servidor: Servidor,
    _farol: Option<Farol>,
    ouvinte: Option<Ouvinte>,
}

static SERVICO: Mutex<Option<Servico>> = Mutex::new(None);

/// Uma operação de rede por vez: sincronizar e parear juntos brigariam
/// pela trava do vault, e o segundo falharia com "em andamento".
static OCUPADO: AtomicBool = AtomicBool::new(false);

/// O que terminou na thread e o laço ainda não mostrou: (aviso, mexeu no
/// disco).
static PRONTO: Mutex<Option<(String, bool)>> = Mutex::new(None);

/// Roda `f` fora da thread da tela. `false` se já há outra rodando.
fn em_fundo(f: impl FnOnce() -> (String, bool) + Send + 'static) -> bool {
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

/// O resultado da operação de fundo, uma vez: (aviso, mexeu no disco).
pub fn colher() -> Option<(String, bool)> {
    PRONTO.lock().unwrap().take()
}

pub fn ocupado() -> bool {
    OCUPADO.load(Ordering::SeqCst)
}

const JA_RODANDO: &str = "já há uma sincronização em andamento — o resultado aparece aqui quando terminar";

fn ligar(vault: &str) -> Result<u16, String> {
    let mut g = SERVICO.lock().unwrap();
    if let Some(s) = g.as_ref().filter(|s| s.vault == vault) {
        return Ok(s.servidor.porta);
    }
    let eu = Estado::do_vault(vault).dispositivo()?;
    let servidor = Servidor::iniciar(vault.into(), anotadinho_sync::PORTA)?;
    let porta = servidor.porta;
    let farol = Farol::acender(eu.id.clone(), eu.nome, porta).ok();
    let ouvinte = Ouvinte::escutar(eu.id).ok();
    *g = Some(Servico { vault: vault.to_string(), servidor, _farol: farol, ouvinte });
    Ok(porta)
}

/// Na abertura do vault: liga se estava ligado, desliga o de outro vault.
pub fn acordar(vault: &str) {
    let mut g = SERVICO.lock().unwrap();
    if g.as_ref().is_some_and(|s| s.vault != vault) {
        *g = None;
    }
    drop(g);
    if Estado::do_vault(vault).config().ligado {
        let _ = ligar(vault);
    }
}

fn endereco(porta: u16) -> String {
    format!("{}:{porta}", anotadinho_sync::ip_local().map(|i| i.to_string()).unwrap_or_else(|| "este-ip".into()))
}

/// Liga ou desliga o atendimento. Devolve o aviso.
pub fn alternar(vault: &str) -> Result<String, String> {
    let estado = Estado::do_vault(vault);
    let mut c = estado.config();
    c.ligado = !c.ligado;
    estado.gravar_config(&c)?;
    if c.ligado {
        Ok(format!("atendendo na rede em {}", endereco(ligar(vault)?)))
    } else {
        *SERVICO.lock().unwrap() = None;
        Ok("sincronização desligada nesta máquina".into())
    }
}

/// Abre um convite (ligando o atendimento, se preciso).
pub fn convidar(vault: &str) -> Result<String, String> {
    let estado = Estado::do_vault(vault);
    let c = estado.config();
    if !c.ligado {
        estado.gravar_config(&Config { ligado: true, ..c })?;
    }
    let porta = ligar(vault)?;
    let codigo = SERVICO.lock().unwrap().as_ref().map(|s| s.servidor.convidar()).unwrap_or_default();
    Ok(format!("código {codigo} — digite na outra máquina, com o endereço {} (vale 10 min)", endereco(porta)))
}

fn porta_atual() -> u16 {
    SERVICO.lock().unwrap().as_ref().map(|s| s.servidor.porta).unwrap_or(0)
}

/// `texto` é "endereço código": o que a pessoa digitou na entrada. O
/// pareamento roda em fundo; o aviso devolvido é o de "começou".
pub fn parear(vault: &str, texto: &str) -> Result<String, String> {
    let mut partes = texto.split_whitespace();
    let (Some(end), Some(codigo)) = (partes.next(), partes.next()) else {
        return Err("digite o endereço e o código, separados por espaço (ex.: 192.168.0.12 7KQ2M-X9PRT)".into());
    };
    let end = if end.contains(':') { end.to_string() } else { format!("{end}:{}", anotadinho_sync::PORTA) };
    let (vault, codigo, porta) = (vault.to_string(), codigo.to_string(), porta_atual());
    let aviso = format!("pareando com {end}…");
    let comecou = em_fundo(move || {
        let r = match anotadinho_sync::parear(std::path::Path::new(&vault), &end, &codigo, porta) {
            Ok(p) => format!("pareado com {} — sincronize pela barra (Sincronizar: agora)", p.nome),
            Err(e) => e,
        };
        (r, false)
    });
    if comecou { Ok(aviso) } else { Err(JA_RODANDO.into()) }
}

/// Os pares a chamar, (id, nome): todos, ou só os que anunciaram há pouco.
fn alvos(vault: &str, so_perto: bool) -> Vec<(String, String)> {
    let estado = Estado::do_vault(vault);
    let vistos = SERVICO.lock().unwrap().as_ref().and_then(|s| s.ouvinte.as_ref()).map(|o| o.vistos()).unwrap_or_default();
    let _ = descoberta::atualizar_pares(&estado, &vistos);
    estado.pares().into_iter().filter(|p| !so_perto || vistos.iter().any(|v| v.id == p.id)).map(|p| (p.id, p.nome)).collect()
}

/// Sincroniza com os pares em fundo. Uma linha por par chega por `colher`.
fn sincronizar_em_fundo(vault: &str, alvos: Vec<(String, String)>, quando: &str) -> bool {
    let (vault, quando, porta) = (vault.to_string(), quando.to_string(), porta_atual());
    em_fundo(move || {
        let mut mexeu = false;
        let linhas: Vec<String> = alvos
            .iter()
            .map(|(id, nome)| match anotadinho_sync::sincronizar(std::path::Path::new(&vault), id, None, porta, &quando) {
                Ok(r) => {
                    mexeu |= !r.nada();
                    r.resumo()
                }
                Err(e) => format!("{nome}: {e}"),
            })
            .collect();
        (linhas.join(" · "), mexeu)
    })
}

/// Sincroniza agora com todos os pares. Devolve o aviso de "começou".
pub fn agora(vault: &str, quando: &str) -> Result<String, String> {
    let alvos = alvos(vault, false);
    if alvos.is_empty() {
        return Err("nenhuma máquina pareada: gere um código numa e pareie na outra".into());
    }
    if sincronizar_em_fundo(vault, alvos, quando) {
        Ok("sincronizando…".into())
    } else {
        Err(JA_RODANDO.into())
    }
}

/// Liga ou desliga a sincronização automática. Ligar o automático liga o
/// atendimento: sem ele, ninguém acha esta máquina na rede.
pub fn alternar_automatico(vault: &str) -> Result<String, String> {
    let estado = Estado::do_vault(vault);
    let mut c = estado.config();
    c.automatico = !c.automatico;
    if c.automatico {
        c.ligado = true;
    }
    estado.gravar_config(&c)?;
    if c.automatico {
        ligar(vault)?;
        Ok("sincronização automática ligada: a cada 45 s com as máquinas pareadas que estiverem na rede".into())
    } else {
        Ok("sincronização automática desligada".into())
    }
}

/// A volta do automático, chamada pelo laço a cada ~45 s: só com quem
/// anunciou há pouco — chamar par desligado é esperar o tempo de conexão
/// à toa. `true` se começou uma sincronização.
pub fn vigiar(vault: &str, quando: &str) -> bool {
    let c = Estado::do_vault(vault).config();
    if !c.ligado || !c.automatico || ocupado() {
        return false;
    }
    let alvos = alvos(vault, true);
    !alvos.is_empty() && sincronizar_em_fundo(vault, alvos, quando)
}

/// As máquinas pareadas: (nome, detalhe).
pub fn pares(vault: &str) -> Vec<(String, String)> {
    let estado = Estado::do_vault(vault);
    let vistos = SERVICO.lock().unwrap().as_ref().and_then(|s| s.ouvinte.as_ref()).map(|o| o.vistos()).unwrap_or_default();
    // O endereço anunciado entra antes de mostrar, como na janela.
    let _ = descoberta::atualizar_pares(&estado, &vistos);
    estado
        .pares()
        .into_iter()
        .map(|p| {
            let perto = if vistos.iter().any(|v| v.id == p.id) { "na rede · " } else { "" };
            (p.nome, format!("{perto}{} · última: {}", p.endereco.unwrap_or_else(|| "sem endereço".into()), p.ultima.unwrap_or_else(|| "nunca".into())))
        })
        .collect()
}
