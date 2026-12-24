//! The THIR: the typed tree that typeck emits and lowering to MIR reads (pipeline plan, "Where inference
//! variables live: DECIDED"). It holds the types of the items; the typed bodies come with the next steps.

mod item;
mod table;
#[cfg(test)]
mod tests;
mod types;
pub mod visualize;

pub use item::*;
pub use table::*;
pub use types::*;
