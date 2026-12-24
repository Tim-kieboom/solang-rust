//! THIR to MIR: each function body becomes basic blocks over places. A body with something that cannot be
//! lowered yet is left out with a fault; so is one with an error in it, whose fault is already reported.

mod body;
mod call;
mod fault;
mod flow;
mod operator;
mod pattern;
mod place;
mod variant;

pub use fault::{BuildFault, BuildFaultKind, BuildFaultTag};
use faults::Faultable;
use mir::Mir;
use thir::{Item, Signature, Thir};
use utils::collections::array::Arr;

/// Lowers the typed function bodies of a crate.
pub fn lower_crate(thir: &Thir) -> (Mir, Vec<BuildFault>) {
    let mut faults = Vec::new();
    let mut mir = Mir::new(thir.krate(), thir.types().clone());
    for (def, source) in thir.bodies() {
        let Some(Item::Function(signature)) = thir.item(def) else {
            continue;
        };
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
    // what cannot be lowered of a default is reported where a call writes it out
    for (def, position, source) in thir.defaults() {
        let Some(Item::Function(signature)) = thir.item(def) else {
            continue;
        };
        let Some(parameter) = signature.parameters.get(position) else {
            continue;
        };
        let of_default = Signature {
            this: None,
            parameters: Arr::from_vec(
                signature
                    .parameters
                    .iter()
                    .take(position)
                    .cloned()
                    .collect(),
            ),
            return_type: parameter.r#type,
            ..signature.clone()
        };
        if let Ok(Some(body)) = body::lower(thir, &mut mir, &of_default, source) {
            mir.insert_default(def, position, body);
        }
    }
    (mir, faults)
}
