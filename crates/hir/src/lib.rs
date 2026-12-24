//! The HIR: the syntax tree after name resolution and desugaring (pipeline plan, "Resolve and HIR: DECIDED").
//!
//! It is untyped. Names are [`Resolution`]; `for`, `while`, `?`, `x.copy`, labelled blocks and generators are written
//! with the few nodes of [`ExpressionKind`] and carry an [`Origin`] that says which sugar made them; operators stay
//! operators. Signatures ([`Item`]) never hold a body, only a [`BodyId`]. This crate is the model; the
//! lowering from the AST and the printer are separate steps.

mod body;
mod expression;
mod ids;
mod item;
mod pattern;
mod resolution;
mod types;

pub use body::*;
pub use expression::*;
pub use ids::*;
pub use item::*;
pub use pattern::*;
pub use resolution::*;
pub use types::*;

pub mod visualize;

#[cfg(test)]
mod tests;
