//! Voz no Anotadinho (ciclo 548).
//!
//! Quatro peças, cada uma atrás de uma interface pra ser trocada sozinha:
//!
//! - `captura`: o microfone (cpal), igual na janela, na TUI e no CLI;
//! - `transcricao::Transcritor`: áudio → texto (hoje o `whisper-cli`);
//! - `interprete::Interprete`: texto → ações (hoje a fala como veio;
//!   amanhã um LLM pequeno local, que já tem o cliente em `LlmLocal`);
//! - `locutor::Locutor`: texto → fala, pra ouvir a resposta do agente.
//!
//! O agente grande do meio é o que o app já tem: a conversa do projeto.

pub mod audio;
pub mod captura;
pub mod config;
pub mod ditado;
pub mod interprete;
pub mod locutor;
pub mod modelos;
pub mod transcricao;

pub use audio::Audio;
pub use config::Config;
pub use ditado::{Ditado, Resultado};
pub use interprete::{Acao, Contexto, Destino};
