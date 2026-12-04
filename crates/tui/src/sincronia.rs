//! A sincronização na rede local, do lado da TUI (ciclo 542).
//!
//! O serviço (servidor + anúncio) vive enquanto o vault estiver aberto e a
//! configuração disser "ligado" — a mesma de `.anotadinho/sync/config.json`
//! que a janela usa, então ligar num lado vale pros dois.

use std::sync::Mutex;

use anotadinho_sync::{descoberta, Config, Estado, Farol, Ouvinte, Servidor};

struct Servico {
    vault: String,
    servidor: Servidor,
    _farol: Option<Farol>,
    ouvinte: Option<Ouvinte>,
}

static SERVICO: Mutex<Option<Servico>> = Mutex::new(None);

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

/// `texto` é "endereço código": o que a pessoa digitou na entrada.
pub fn parear(vault: &str, texto: &str) -> Result<String, String> {
    let mut partes = texto.split_whitespace();
    let (Some(end), Some(codigo)) = (partes.next(), partes.next()) else {
        return Err("digite o endereço e o código, separados por espaço (ex.: 192.168.0.12 7KQ2M-X9PRT)".into());
    };
    let end = if end.contains(':') { end.to_string() } else { format!("{end}:{}", anotadinho_sync::PORTA) };
    let p = anotadinho_sync::parear(std::path::Path::new(vault), &end, codigo, porta_atual())?;
    Ok(format!("pareado com {} — sincronize pela barra (Sincronizar: agora)", p.nome))
}

/// Sincroniza com todos os pares. Devolve uma linha por par.
pub fn agora(vault: &str, quando: &str) -> Result<String, String> {
    let estado = Estado::do_vault(vault);
    if let Some(o) = SERVICO.lock().unwrap().as_ref().and_then(|s| s.ouvinte.as_ref()) {
        let _ = descoberta::atualizar_pares(&estado, &o.vistos());
    }
    let pares = estado.pares();
    if pares.is_empty() {
        return Err("nenhuma máquina pareada: gere um código numa e pareie na outra".into());
    }
    let porta = porta_atual();
    let linhas: Vec<String> = pares
        .iter()
        .map(|p| match anotadinho_sync::sincronizar(std::path::Path::new(vault), &p.id, None, porta, quando) {
            Ok(r) => r.resumo(),
            Err(e) => format!("{}: {e}", p.nome),
        })
        .collect();
    Ok(linhas.join(" · "))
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
