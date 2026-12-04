//! `anotadinho-cli sync` (ciclo 540): sincronizar o vault com outra máquina
//! da rede, sem a janela aberta.

use std::time::Duration;

use anotadinho_sync::{descoberta, Estado, Farol, Ouvinte, Servidor};
use clap::Subcommand;

#[derive(Subcommand)]
pub(crate) enum SyncCommand {
    /// Quem é esta máquina; com `--nome`, troca o nome que os outros veem.
    Eu {
        #[arg(long)]
        nome: Option<String>,
    },
    /// Atende os pares e se anuncia na rede até o Ctrl+C. Com `--parear`,
    /// abre um convite e mostra o código.
    Servir {
        #[arg(long, default_value_t = anotadinho_sync::PORTA)]
        porta: u16,
        #[arg(long)]
        parear: bool,
    },
    /// Pareia com a máquina que mostrou o código.
    Parear {
        /// `ip:porta` dela (o `servir` mostra).
        endereco: String,
        codigo: String,
    },
    /// As máquinas pareadas.
    Pares,
    /// Sincroniza agora com um par, ou com todos os que responderem.
    Agora {
        /// Nome ou id do par. Omitido: todos.
        par: Option<String>,
        /// Onde ele está, se não for o endereço lembrado.
        #[arg(long)]
        endereco: Option<String>,
    },
    /// Quem está se anunciando na rede.
    Descobrir {
        #[arg(long, default_value_t = 4)]
        segundos: u64,
    },
    /// Esquece um par: some o segredo, e ele precisa parear de novo.
    Esquecer { par: String },
}

pub(crate) fn rodar(vault: &str, json: bool, acao: SyncCommand) -> Result<(), String> {
    let estado = Estado::do_vault(vault);
    match acao {
        SyncCommand::Eu { nome } => {
            let d = match nome {
                Some(n) => estado.renomear(&n)?,
                None => estado.dispositivo()?,
            };
            println!("{}  {}", d.nome, d.id);
        }
        SyncCommand::Servir { porta, parear } => {
            let eu = estado.dispositivo()?;
            let srv = Servidor::iniciar(vault.into(), porta)?;
            let _farol = Farol::acender(eu.id.clone(), eu.nome.clone(), srv.porta);
            println!("{} atendendo na porta {} — Ctrl+C encerra", eu.nome, srv.porta);
            if parear {
                println!("código de pareamento (vale 10 minutos): {}", srv.convidar());
            }
            let mut vistas = srv.atendidas.load(std::sync::atomic::Ordering::Relaxed);
            let mut pares = estado.pares().len();
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let agora = srv.atendidas.load(std::sync::atomic::Ordering::Relaxed);
                if agora != vistas {
                    println!("sincronizado ({})", crate::agora_legivel());
                    vistas = agora;
                }
                let n = estado.pares().len();
                if n != pares {
                    if let Some(p) = estado.pares().last() {
                        println!("pareado com {}", p.nome);
                    }
                    pares = n;
                }
            }
        }
        SyncCommand::Parear { endereco, codigo } => {
            let p = anotadinho_sync::parear(std::path::Path::new(vault), &endereco, &codigo, 0)?;
            println!("pareado com {} — sincronize com `sync agora {}`", p.nome, p.nome);
        }
        SyncCommand::Pares => {
            let pares = estado.pares();
            if json {
                // O segredo não sai pela saída padrão.
                let v: Vec<_> = pares.iter().map(|p| serde_json::json!({"id": p.id, "nome": p.nome, "endereco": p.endereco, "ultima": p.ultima})).collect();
                return crate::print_json(&v);
            }
            if pares.is_empty() {
                println!("nenhum par: abra um convite com `sync servir --parear` numa máquina e `sync parear` na outra");
            }
            for p in pares {
                println!("{}  {}  última: {}", p.nome, p.endereco.as_deref().unwrap_or("—"), p.ultima.as_deref().unwrap_or("nunca"));
            }
        }
        SyncCommand::Agora { par, endereco } => {
            let eu = estado.dispositivo()?;
            // Um olhar rápido na rede: o IP do par pode ter mudado.
            if let Ok(o) = Ouvinte::escutar(eu.id) {
                std::thread::sleep(Duration::from_secs(2));
                let _ = descoberta::atualizar_pares(&estado, &o.vistos());
            }
            let alvos: Vec<String> = match par {
                Some(p) => vec![p],
                None => estado.pares().into_iter().map(|p| p.id).collect(),
            };
            if alvos.is_empty() {
                return Err("nenhum par pra sincronizar".into());
            }
            let mut falhas = 0;
            for alvo in alvos {
                match anotadinho_sync::sincronizar(std::path::Path::new(vault), &alvo, endereco.as_deref(), 0, &crate::agora_legivel()) {
                    Ok(r) if json => crate::print_json(&r)?,
                    Ok(r) => {
                        println!("{}", r.resumo());
                        for c in &r.propostas {
                            println!("  pra revisar: {c} (a versão de {} está em `propostas`)", r.par);
                        }
                        for c in &r.conflitos {
                            println!("  conflito: {c}");
                        }
                    }
                    Err(e) => {
                        falhas += 1;
                        eprintln!("{alvo}: {e}");
                    }
                }
            }
            if falhas > 0 {
                return Err(format!("{falhas} sincronização(ões) não deram certo"));
            }
        }
        SyncCommand::Descobrir { segundos } => {
            let eu = estado.dispositivo()?;
            let vistos = anotadinho_sync::procurar(&eu.id, Duration::from_secs(segundos))?;
            let _ = descoberta::atualizar_pares(&estado, &vistos);
            let pares = estado.pares();
            if vistos.is_empty() {
                println!("ninguém se anunciou em {segundos}s");
            }
            for v in vistos {
                let marca = if pares.iter().any(|p| p.id == v.id) { "pareado" } else { "não pareado" };
                println!("{}  {}  ({marca})", v.nome, v.endereco);
            }
        }
        SyncCommand::Esquecer { par } => {
            let id = estado.pares().into_iter().find(|p| p.id == par || p.nome == par).map(|p| p.id).ok_or_else(|| format!("nenhum par chamado {par}"))?;
            estado.esquecer(&id)?;
            println!("esquecido");
        }
    }
    Ok(())
}
