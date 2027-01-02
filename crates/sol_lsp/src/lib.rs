//! The language server of sol: it says in the editor what `sol check` says. It publishes diagnostics and nothing
//! else yet.
//!
//! [`Server`] takes and gives messages, without any input or output of its own; `main.rs` connects it to standard
//! input and output with [`transport`].

mod diagnostics;
mod documents;
mod project;
mod server;
pub mod transport;
mod uri;

pub use server::Server;
