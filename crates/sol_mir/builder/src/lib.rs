//! THIR to MIR: each function body becomes basic blocks over places. A body with something that cannot be
//! lowered yet is left out with a fault; so is one with an error in it, whose fault is already reported.

mod body;
mod call;
mod convert;
mod fault;
mod flow;
mod operator;
mod pattern;
mod place;
mod variant;

pub use fault::{BuildFault, BuildFaultKind, BuildFaultTag};

use collect::DefId;
use faults::Faultable;
use mir::Mir;
use thir::Closure;
use thir::{Item, Signature, Thir, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::Span,
};
use vocab::Ident;

/// Lowers the typed function bodies of a crate.
pub fn lower_crate(thir: &Thir) -> (Mir, Vec<BuildFault>) {
    let mut faults = Vec::new();
    let mut mir = Mir::new(thir.krate(), thir.types().clone());
    for (def, source) in thir.bodies() {
        let constant;
        let signature = match thir.item(def) {
            Some(Item::Function(signature) | Item::Closure(Closure { signature, .. })) => signature,
            Some(Item::Global(r#type)) => {
                constant = constant_signature(*r#type);
                &constant
            }
            _ => continue,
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
    for instance in thir.instances() {
        match body::lower(thir, &mut mir, &instance.signature, &instance.body) {
            Ok(Some(body)) => {
                mir.insert_instance(instance.def, instance.arguments.clone(), body);
            }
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
        let Some(of_default) = default_signature(thir, def, position) else {
            continue;
        };
        if let Ok(Some(body)) = body::lower(thir, &mut mir, &of_default, source) {
            mir.insert_default(def, position, body);
        }
    }
    (mir, faults)
}

/// The body of an expression whose value is asked for, which takes nothing as a constant does. `None` when it cannot be
/// built: something it calls may not be typed yet.
pub fn lower_query(thir: &Thir, mir: &mut Mir, source: &thir::Body) -> Option<mir::Body> {
    let r#type = source.expression(source.value()?).r#type;
    body::lower(thir, mir, &constant_signature(r#type), source)
        .ok()
        .flatten()
}

/// A constant as a function: it takes nothing and gives its value.
fn constant_signature(r#type: TypeId) -> Signature {
    let mut names = SharedStrFactory::default();
    Signature {
        name: Ident::new(&mut names, "const", Span::new_error()),
        generics: Default::default(),
        bounds: Arr::new(),
        receiver: None,
        this: None,
        parameters: Arr::new(),
        return_type: r#type,
        safety: ast::Safety::Safe,
        foreign: None,
        borrowing: None,
    }
}

/// A default as a function: that of a parameter takes the parameters before it, that of a field nothing.
fn default_signature(thir: &Thir, def: DefId, position: usize) -> Option<Signature> {
    match thir.item(def)? {
        Item::Function(signature) => {
            let parameter = signature.parameters.get(position)?;
            let earlier = signature.parameters.iter().take(position);
            Some(Signature {
                this: None,
                parameters: Arr::from_vec(earlier.cloned().collect()),
                return_type: parameter.r#type,
                ..signature.clone()
            })
        }
        Item::Struct(declaration) => {
            let field = declaration.fields.get(position)?;
            Some(Signature {
                name: field.name.clone(),
                generics: declaration.generics.clone(),
                bounds: Arr::new(),
                receiver: None,
                this: None,
                parameters: Arr::new(),
                return_type: field.r#type,
                safety: ast::Safety::Safe,
                foreign: None,
                borrowing: None,
            })
        }
        _ => None,
    }
}
