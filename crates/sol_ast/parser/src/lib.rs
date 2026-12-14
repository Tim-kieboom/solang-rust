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
//! Everything public is re-exported flat from the crate root.

mod expression;
mod file;
mod item;
mod statement;
mod support;
#[cfg(test)]
mod testing;
mod ty;

pub use expression::*;
pub use file::{FileParser, parse_file};
pub use item::*;
pub use statement::*;
pub use support::*;
pub use ty::{starts_type, ty, type_arguments};
