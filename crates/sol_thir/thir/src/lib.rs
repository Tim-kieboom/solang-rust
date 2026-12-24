//! The THIR: the typed tree that typeck emits and lowering to MIR reads (pipeline plan, "Where inference
//! variables live: DECIDED"). It holds the types of the items and their typed bodies.

mod body;
mod item;
mod shape;
mod table;
#[cfg(test)]
mod tests;
mod types;
pub mod visualize;

pub use body::*;
pub use item::*;
pub use shape::*;
pub use table::*;
pub use types::*;
