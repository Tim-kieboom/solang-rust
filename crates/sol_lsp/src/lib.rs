//! The language server of sol: it says in the editor what `sol check` says. It publishes diagnostics and answers
//! hovers with types.
//!
//! [`Server`] takes and gives messages, without any input or output of its own; `main.rs` connects it to standard
//! input and output with [`transport`].

mod compile;
mod diagnostics;
mod documents;
mod hover;
mod position;
mod project;
mod server;
pub mod transport;
mod uri;

pub use server::Server;
