// `Fault` carries a span, a kind and a debug backtrace: boxing it would touch every `?` of the parser, and the error path is cold.
#![allow(clippy::result_large_err)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::todo, clippy::unreachable)
)]

//! The sol parser: one [`FileParser`] per file, built from small functions that each parse one production of
//! `docs/GRAMMAR.md`.
//!
//! - `support`: grammar-free machinery (errors, lists, recovery, loop guards, statement classification)
//! - `ty`: types
//! - `expression`: operators, primary expressions, `match` and its patterns
//! - `statement`: statements, blocks, and the patterns of declarations
//! - `item`: what a file holds (imports, functions, methods, struct / union / enum / trait)
//! - `file`: the concrete parser and the `parse_file` driver
//!
//! Only [`parse_file`] and [`FileParser`] are public. The helpers are re-exported flat inside the crate.

mod expression;
mod fault;
mod file;
mod item;
mod statement;
mod support;
#[cfg(test)]
mod tests;
mod ty;

pub use fault::{Fault, FaultKind, FaultTag};
pub use file::{FileParser, ParseOutcome, parse_file, parse_file_as};
type FaultCursor<'source, 'sinks> = tokenizer::Cursor<'source, 'sinks, Fault>;

pub(crate) use expression::*;
pub(crate) use item::*;
pub(crate) use statement::*;
pub(crate) use support::*;
pub(crate) use ty::{starts_type, ty};
