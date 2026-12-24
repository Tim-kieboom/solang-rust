//! The layouts of one crate: of its structs and `distinct` types, and of every type its MIR names.

use std::collections::{BTreeMap, BTreeSet};

use ast::AliasKind;
use collect::DefId;
use faults::Faultable;
use mir::Mir;
use resolve::Crates;
use thir::{Item, Shapes, Thir, Type, TypeId, TypeTable};
use vocab::Target;

use crate::{Layout, LayoutError, LayoutFault, LayoutFaultKind, Layouts};

/// What could be laid out.
#[derive(Debug, Clone, Default)]
pub struct CrateLayouts {
    items: BTreeMap<DefId, Layout>,
    types: BTreeMap<TypeId, Layout>,
}

impl CrateLayouts {
    /// The layout of a struct or `distinct` type of the crate.
    pub fn item(&self, def: DefId) -> Option<&Layout> {
        self.items.get(&def)
    }

    /// The layout of a type of the MIR.
    pub fn of(&self, r#type: TypeId) -> Option<&Layout> {
        self.types.get(&r#type)
    }
}

/// Lays out the types of the crate on `target`. A type whose layout is not built yet, or that is wrong, is
/// left out: its fault is already reported. `crates` says where the definitions are.
pub fn lay_out_crate(
    thir: &Thir,
    mir: &Mir,
    crates: &Crates,
    target: Target,
) -> (CrateLayouts, Vec<LayoutFault>) {
    let mut program = Program {
        crates,
        layouts: Layouts::new(thir, mir.types(), target),
        cycles: BTreeSet::new(),
        found: CrateLayouts::default(),
        faults: Vec::new(),
    };
    // the items first: a type that no body names can be wrong too
    for (def, item) in thir.items() {
        if is_nominal(item) {
            program.item(def);
        }
    }
    for r#type in mir.types().ids() {
        let layout = program.layouts.of(r#type);
        if let Ok(layout) = program.layouts.addressable(layout) {
            program.found.types.insert(r#type, layout);
        }
    }
    for (def, body) in mir.bodies() {
        program.body(def, body);
    }
    (program.found, program.faults)
}

/// The layouts of every type of `types`, those of a monomorphized program. An instance of a generic type that
/// holds itself by value is found only here: its fault comes with the layouts.
pub fn lay_out_types(
    shapes: &dyn Shapes,
    types: &TypeTable,
    crates: &Crates,
    target: Target,
) -> (CrateLayouts, Vec<LayoutFault>) {
    let mut layouts = Layouts::new(shapes, types, target);
    let mut found = CrateLayouts::default();
    let mut cycles = BTreeSet::new();
    let mut faults = Vec::new();
    for r#type in types.ids() {
        let layout = layouts.of(r#type);
        match layouts.addressable(layout) {
            Ok(layout) => {
                found.types.insert(r#type, layout);
            }
            // without type arguments the cycle is reported by the crate that declares it
            Err(LayoutError::InfiniteSize(first))
                if matches!(
                    types.get(r#type),
                    Type::Named { arguments, .. } if !arguments.is_empty()
                ) && cycles.insert(first) =>
            {
                let definition = crates.definition(first);
                let name = match definition {
                    Some(definition) => (&**definition.name()).into(),
                    None => "<missing definition>".into(),
                };
                let kind = LayoutFaultKind::InfiniteSize { name };
                faults.push(match definition {
                    Some(definition) => LayoutFault::new_error(kind, definition.span()),
                    None => LayoutFault::new_empty_span(kind),
                });
            }
            Err(_) => (),
        }
    }
    (found, faults)
}

/// Whether the item is a type of its own: a struct, an enum or a `distinct` type.
pub(crate) fn is_nominal(item: &Item) -> bool {
    match item {
        Item::Struct(_) | Item::Enum(_) => true,
        Item::Alias(alias) => alias.alias == AliasKind::Distinct,
        Item::Function(_) | Item::Global(_) => false,
    }
}

struct Program<'a> {
    crates: &'a Crates,
    layouts: Layouts<'a>,
    /// the cycles of types that are reported, each by its first type
    cycles: BTreeSet<DefId>,
    found: CrateLayouts,
    faults: Vec<LayoutFault>,
}

impl Program<'_> {
    fn item(&mut self, def: DefId) {
        let layout = self.layouts.named(def, &[]);
        match self.layouts.addressable(layout) {
            Ok(layout) => {
                self.found.items.insert(def, layout);
            }
            Err(LayoutError::InfiniteSize(first)) => {
                if self.cycles.insert(first) {
                    let name = self.name(first);
                    self.fault(LayoutFaultKind::InfiniteSize { name }, first);
                }
            }
            Err(LayoutError::TooLarge) => self.too_large(def),
            Err(LayoutError::Unsized | LayoutError::Unsupported) => (),
        }
    }

    /// A local of a body may have a type that no item does, such as a large array.
    fn body(&mut self, def: DefId, body: &mir::Body) {
        let too_large = body.locals().any(|(_, local)| {
            let layout = self.layouts.of(local.r#type);
            self.layouts.addressable(layout) == Err(LayoutError::TooLarge)
        });
        if too_large {
            self.too_large(def);
        }
    }

    fn too_large(&mut self, def: DefId) {
        let what = format!(
            "`{}`: a type larger than the target can address",
            self.name(def)
        );
        self.fault(LayoutFaultKind::NotYetSupported { what: what.into() }, def);
    }

    fn name(&self, def: DefId) -> Box<str> {
        match self.crates.definition(def) {
            Some(definition) => (&**definition.name()).into(),
            None => "<missing definition>".into(),
        }
    }

    /// A fault at the declaration of `def`.
    fn fault(&mut self, kind: LayoutFaultKind, def: DefId) {
        let fault = match self.crates.definition(def) {
            Some(definition) => LayoutFault::new_error(kind, definition.span()),
            None => LayoutFault::new_empty_span(kind),
        };
        self.faults.push(fault);
    }
}
