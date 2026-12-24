//! THIR to MIR: each function body becomes basic blocks over places. A body with something that cannot be
//! lowered yet, or with an error in it, is left out; its fault is already reported or the step that adds it
//! is still to come (docs/TODO.md).

mod body;
mod call;
mod flow;
mod operator;
mod pattern;
mod place;

use mir::Mir;
use thir::{Item, Thir};

/// Lowers the typed function bodies of a crate.
pub fn lower_crate(thir: &Thir) -> Mir {
    let mut mir = Mir::new(thir.krate(), thir.types().clone());
    for (def, source) in thir.bodies() {
        let Some(Item::Function(signature)) = thir.item(def) else {
            continue;
        };
        if let Some(body) = body::lower(thir, &mut mir, signature, source) {
            mir.insert_body(def, body);
        }
    }
    mir
}
