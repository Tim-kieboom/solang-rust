//! The language server of sol: it says in the editor what `sol check` says. It publishes diagnostics answers hovers with types,
//! and leads to definitions.
//!
//! [`Server`] takes and gives messages, without any input or output of its own; `main.rs` connects it to standard
//! input and output with [`transport`].

mod compile;
mod definition;
mod diagnostics;
mod documents;
mod hover;
mod position;
mod project;
mod search;
mod server;
mod std_cache;
pub mod transport;
mod uri;

pub use server::Server;
