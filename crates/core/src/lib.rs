//! Anotadinho core: block model, Markdown parser, properties.
//!
//! Este crate é o coração do Anotadinho. Define o modelo de blocos,
//! parser de Markdown com suporte a block IDs e properties inline,
//! e operações sobre o grafo de páginas.
//!
//! Implementação concreta virá nos próximos ciclos.

#![warn(missing_docs)]

pub mod block;
pub mod edicao;
pub mod inline;
pub mod unidade;
pub mod roteamento;
pub mod render;
pub mod espacial;
pub mod analise;
pub mod navegacao;
pub mod page;
pub mod orcamento;
pub mod permissoes;
pub mod property;
pub mod markdown;
// Movidos da UI no ciclo 149: são lógica pura e o `anotadinho-cli`
// precisa deles pra operar embeds sem passar por WASM.
pub mod date_util;
pub mod embed;
pub mod exportar;
pub mod tabela_md;
pub mod transclusao;
// A grade mensal do calendário saiu da UI no ciclo 306: o terminal
// desenha a mesma grade, e o algoritmo de faixas precisa ser um só.
pub mod calendario;
pub mod agente;
pub mod conversa;
pub mod decisao;
pub mod detalhes;
pub mod diagrama;
pub mod diff;
pub mod envio;
pub mod execucao;
pub mod ferramentas;
pub mod fila;
pub mod avaliacao;
pub mod gatilho;
pub mod guardas;
pub mod fluxo;
pub mod sanitize;
pub mod semente;
pub mod history;
pub mod index;
pub mod inserted_image;
pub mod memoria;
pub mod mescla;
pub mod sincronia;
pub mod links;
pub mod proposta;
pub mod prompt_padrao;
// O módulo Projeto (ciclo 457): projeto, tarefa e a fila de execução.
pub mod projeto;
/// O revisor automático das tarefas (ciclo 522).
pub mod revisor;
/// A base de problemas de um projeto (ciclo 523).
pub mod problemas;
/// Os números de um projeto por papel (ciclo 524).
pub mod numeros;
// Sprints e o plano de projeto (ciclo 469).
pub mod sprint;
pub mod plano;
pub mod query;
pub mod vim;

pub use block::{Block, BlockId, BlockKind};
pub use markdown::MarkdownCodec;
pub use page::{Frontmatter, Page, PageId};
pub use property::Property;
pub use index::PageIndexEntry;
pub use inserted_image::{ImageAlignment, InsertedImage};
pub use query::Query;
