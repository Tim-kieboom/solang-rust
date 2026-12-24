//! THIR to MIR: each function body becomes basic blocks over places. A body with something that cannot be
//! lowered yet is left out with a fault; so is one with an error in it, whose fault is already reported.

mod body;
mod call;
mod fault;
mod flow;
mod operator;
mod pattern;
mod place;

pub use fault::{BuildFault, BuildFaultKind, BuildFaultTag};
use faults::Faultable;
use mir::Mir;
use thir::{Item, Thir};

/// Lowers the typed function bodies of a crate.
pub fn lower_crate(thir: &Thir) -> (Mir, Vec<BuildFault>) {
    let mut faults = Vec::new();
    let mut mir = Mir::new(thir.krate(), thir.types().clone());
    for (def, source) in thir.bodies() {
        let Some(Item::Function(signature)) = thir.item(def) else {
            continue;
        };
        // a generic body is built once per instance
        if !signature.generics.is_empty() {
            continue;
        }
        match body::lower(thir, &mut mir, signature, source) {
            Ok(Some(body)) => mir.insert_body(def, body),
            Ok(None) => (),
            Err(span) => {
                let what = "this function body".into();
                let kind = BuildFaultKind::NotYetSupported { what };
                faults.push(BuildFault::new_error(kind, span));
            }
        }
    }
    (mir, faults)
}
