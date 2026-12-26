//! Lowers the syntax tree to the HIR (pipeline plan, "Resolve and HIR: DECIDED"): resolve and lowering are one
//! pass, per body. A name becomes a [`hir::Resolution`], sugar is written with the few nodes of the HIR, and
//! every node that lowering made up carries the [`hir::Origin`] of the sugar.
//!
//! Every item of a package is lowered: its signature, and the bodies it holds (function bodies, defaults,
//! discriminants, limits, contracts), and so are the functions declared inside a body (the only items the parser
//! allows there).

mod context;
mod expressions;
mod fault;
mod function;
mod items;
mod patterns;
mod scope;
mod statements;
#[cfg(test)]
mod tests;
mod types;

use std::path::Path;

use resolve::{Attached, Crates, Resolver};

pub use fault::{LowerFault, LowerFaultKind, LowerFaultTag};

/// A parsed file with the folder of its package.
#[derive(Debug, Clone, Copy)]
pub struct SourceFile<'a> {
    pub package: &'a Path,
    pub file: &'a ast::File,
}

/// Lowers every item of the crate. `crates` holds the `DefMap` of this crate and of the ones it uses, and
/// `attached` the members this crate attached to other types.
pub fn lower_crate(
    krate: &ast::Crate,
    files: &[SourceFile<'_>],
    crates: &Crates,
    attached: &Attached,
) -> (hir::Hir, Vec<LowerFault>) {
    let resolver = Resolver::new(crates).with_attached(attached);
    let Some(map) = crates.get(krate.id()) else {
        return (hir::Hir::new(krate.id()), Vec::new());
    };

    let mut context = context::Context::new(krate, map, resolver);
    for file in files {
        context.lower_file(file);
    }
    context.finish()
}
