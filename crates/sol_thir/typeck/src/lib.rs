//! Typeck: reads the HIR and emits the THIR (pipeline plan, "Where inference variables live: DECIDED"). So far
//! it gives every item its type; bodies are not checked yet. What it cannot type is a `NotYetSupported` fault.

mod fault;
mod items;
mod types;

use std::collections::{HashMap, HashSet};

use ast::CrateId;
use collect::DefId;
use faults::Faultable;
use hir::{Hir, Item};
use thir::{Thir, TypeId};
use utils::span::Span;

pub use fault::{TypeFault, TypeFaultKind, TypeFaultTag};

/// Types every item of `krate`. `hir_of` gives the HIR of a crate: this one, and the ones it uses, which are
/// read only as far as this crate asks.
pub fn check_crate<'a>(
    krate: CrateId,
    hir_of: impl Fn(CrateId) -> Option<&'a Hir>,
) -> (Thir, Vec<TypeFault>) {
    let thir = Thir::new(krate);
    let Some(hir) = hir_of(krate) else {
        return (thir, Vec::new());
    };
    let members: HashSet<DefId> = items::block_members(hir.items()).collect();
    let mut checked: Vec<&Item> = hir
        .items()
        .filter(|item| !members.contains(&item.def))
        .collect();
    // the order of the faults must not depend on a hash map
    checked.sort_by_key(|item| item.def);

    let mut checker = Checker {
        hir_of,
        thir,
        aliases: HashMap::new(),
        faults: Vec::new(),
    };
    for item in checked {
        if let Some(typed) = checker.item_type(item) {
            checker.thir.insert(item.def, typed);
        }
    }
    (checker.thir, checker.faults)
}

struct Checker<'a, F>
where
    F: Fn(CrateId) -> Option<&'a Hir>,
{
    hir_of: F,
    /// what is built: the typed items and the table their types are in
    thir: Thir,
    aliases: HashMap<DefId, types::AliasState>,
    faults: Vec<TypeFault>,
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(CrateId) -> Option<&'a Hir>,
{
    /// The HIR of a definition of any crate.
    fn item_of(&self, def: DefId) -> Option<&'a Item> {
        (self.hir_of)(def.krate())?.item(def)
    }

    /// Reports that `what` cannot be typed yet.
    fn unsupported<T>(&mut self, what: &str, span: Span) -> Option<T> {
        self.faults.push(TypeFault::new_error(
            TypeFaultKind::NotYetSupported { what: what.into() },
            span,
        ));
        None
    }

    /// [`Checker::unsupported`] where a type is wanted.
    fn unsupported_type(&mut self, what: &str, span: Span) -> TypeId {
        self.unsupported::<TypeId>(what, span)
            .unwrap_or(TypeId::ERROR)
    }
}
