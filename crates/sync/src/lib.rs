//! Sincronizar o vault entre máquinas da rede local (ciclo 540).
//!
//! Sem servidor no meio: cada Anotadinho que quer ser alcançado atende numa
//! porta TCP e se anuncia por broadcast. Duas máquinas pareiam uma vez, com
//! um código curto (`spake2`), e guardam um segredo longo; daí em diante
//! toda conversa é autenticada e cifrada.
//!
//! A decisão de quem fica com o quê é do núcleo (`core::sincronia`); aqui
//! moram o disco, a rede e a criptografia.

pub mod canal;
pub mod cliente;
pub mod cripto;
pub mod descoberta;
pub mod disco;
pub mod estado;
pub mod servidor;

pub use cliente::{parear, sincronizar, Relatorio};
pub use descoberta::{atualizar_pares, procurar, Farol, Ouvinte, Visto};
pub use estado::{ip_local, Config, Dispositivo, Estado, Par};
pub use servidor::{Servidor, PORTA};
