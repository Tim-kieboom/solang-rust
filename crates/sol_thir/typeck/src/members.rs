//! What a type has: its methods and fields, the signatures of functions, and who may see them. Each is worked
//! out once, when it is first asked for, also for a definition of another crate.

use ast::{AliasKind, ArrayKind, Visibility};
use collect::{DefId, DefKind, Definition, Viewer};
use hir::ItemKind;
use resolve::Owner;
use thir::{Type, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::Span,
};
use vocab::Ident;

use crate::{
    Checker,
    items::{Member, opaque},
    traits::{Container, names_of},
};

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The signature of a function, or `None` when it cannot be typed. In this crate its faults are
    /// reported; those of another crate are not, the caller says what it cannot use.
    pub(crate) fn signature_of(&mut self, def: DefId) -> Option<thir::Signature> {
        if let Some(signature) = self.signatures.get(&def) {
            return signature.clone();
        }
        let item = self.item_of(def)?;
        let ItemKind::Function(function) = &item.kind else {
            return None;
        };
        let reported = self.faults.len();
        let scope = self.scope_of(def, &function.generics);
        let mut signature = self.with_parameters(scope, |checker| {
            checker.member_signature(def, function, item.span)
        });
        if def.krate() != self.thir.krate() && self.faults.len() > reported {
            self.faults.truncate(reported);
            signature = None;
        }
        self.signatures.insert(def, signature.clone());
        signature
    }

    /// The signature of `function`, which may be a method of a trait or of an impl.
    fn member_signature(
        &mut self,
        def: DefId,
        function: &'a hir::Function,
        span: Span,
    ) -> Option<thir::Signature> {
        let member = match self.container(def) {
            None => None,
            Some(Container::Implementation(_, implementation)) => {
                let receiver = self.lower_head(&implementation.receiver, None);
                let mut before_bounds = self.parameter_bounds(&implementation.generics);
                let written = &implementation.generics.parameters;
                for (at, (asked, parameter)) in
                    before_bounds.iter_mut().zip(written.iter()).enumerate()
                {
                    asked.callable = self.callable_of(&parameter.bounds, Some(receiver));
                    asked.arguments = self.bound_arguments(&parameter.bounds, at, &parameter.name);
                }
                Some(Member {
                    receiver,
                    before: names_of(&implementation.generics),
                    before_bounds,
                    after: None,
                })
            }
            // `This` is a type parameter of its own, after those the method declares
            Some(Container::Trait(r#trait)) => {
                let unnamed = function
                    .parameters
                    .iter()
                    .filter(|parameter| opaque(&parameter.r#type))
                    .count();
                let index = (function.generics.parameters.len() + unnamed) as u32;
                let name = Ident::new(&mut SharedStrFactory::default(), "This", span);
                let this = Type::Parameter {
                    index,
                    name: name.str.clone(),
                };
                Some(Member {
                    receiver: self.thir.intern(this),
                    before: Arr::new(),
                    before_bounds: Vec::new(),
                    after: Some((name, r#trait)),
                })
            }
        };
        let mut signature = self.signature(def, function, span, member)?;
        signature.borrowing = self.borrowing_of(def, function);
        Some(signature)
    }

    /// The fields of a struct, like [`Checker::signature_of`].
    pub(crate) fn structure_of(&mut self, def: DefId) -> Option<thir::Struct> {
        // a closure is no item that is written: it is made where its body is checked
        if let Some(thir::Item::Closure(closure)) = self.thir.item(def) {
            return Some(closure.structure.clone());
        }
        if let Some(structure) = self.structures.get(&def) {
            return structure.clone();
        }
        let item = self.item_of(def)?;
        let ItemKind::Struct(declaration) = &item.kind else {
            return None;
        };
        let reported = self.faults.len();
        self.no_representation(&item.attributes);
        for field in &*declaration.fields {
            self.no_condition(&field.attributes);
        }
        let scope = vec![(def, names_of(&declaration.generics))];
        let mut structure =
            self.with_parameters(scope, |checker| checker.structure(declaration, item.span));
        if def.krate() != self.thir.krate() && self.faults.len() > reported {
            self.faults.truncate(reported);
            structure = None;
        }
        self.structures.insert(def, structure.clone());
        structure
    }

    /// The struct as it is written, for what the THIR leaves out: visibility and defaults.
    pub(crate) fn declared_struct(&self, def: DefId) -> Option<&'a hir::Struct> {
        match &self.item_of(def)?.kind {
            ItemKind::Struct(declaration) => Some(declaration),
            _ => None,
        }
    }

    /// The method or associated function `name` of `receiver`: `None` when the type cannot have any that
    /// typeck can find (a type without a name), `Some(None)` when it has none of that name.
    pub(crate) fn method(&mut self, receiver: TypeId, name: &str) -> Option<Option<DefId>> {
        let (owner, own) = match self.thir.types().get(receiver) {
            Type::Named { def, .. } => {
                let own = self
                    .program
                    .crates
                    .get(def.krate())
                    .map(|map| map.members_of(*def))
                    .unwrap_or_default();
                (Owner::Definition(*def), own)
            }
            Type::Primitive(primitive) => (Owner::Primitive(*primitive), &[][..]),
            Type::Array {
                kind: ArrayKind::Unsized,
                ..
            } => (Owner::Slices, &[][..]),
            _ => return None,
        };
        let attached = self
            .program
            .attached
            .iter()
            .flat_map(|attached| attached.members_of(&owner));
        let found = own
            .iter()
            .copied()
            .chain(attached)
            .find(|member| self.is_method(*member, name));
        Some(found.or_else(|| self.alias_method(receiver, name)))
    }

    /// The casts written for `receiver` that take `takes` values.
    pub(crate) fn casts(&self, receiver: TypeId, takes: usize) -> Vec<DefId> {
        let (owner, own) = match self.thir.types().get(receiver) {
            Type::Named { def, .. } => {
                let map = self.program.crates.get(def.krate());
                let own = map.map(|map| map.members_of(*def)).unwrap_or_default();
                (Owner::Definition(*def), own)
            }
            Type::Primitive(primitive) => (Owner::Primitive(*primitive), &[][..]),
            _ => return Vec::new(),
        };
        let attached = self.program.attached.iter();
        let attached = attached.flat_map(|attached| attached.members_of(&owner));
        own.iter()
            .copied()
            .chain(attached)
            .filter(|&member| {
                self.definition(member)
                    .is_some_and(|definition| definition.kind() == DefKind::Cast)
                    && matches!(
                        self.item_of(member).map(|item| &item.kind),
                        Some(ItemKind::Function(it)) if it.parameters.len() == takes
                    )
            })
            .collect()
    }

    /// The names of the methods attached to `receiver`.
    pub(crate) fn method_names(&self, receiver: TypeId) -> Vec<&'a str> {
        let (owner, own) = match self.thir.types().get(receiver) {
            Type::Named { def, .. } => {
                let map = self.program.crates.get(def.krate());
                let own = map.map(|map| map.members_of(*def)).unwrap_or_default();
                (Owner::Definition(*def), own)
            }
            Type::Primitive(primitive) => (Owner::Primitive(*primitive), &[][..]),
            _ => return Vec::new(),
        };
        let attached = self.program.attached.iter();
        let attached = attached.flat_map(|attached| attached.members_of(&owner));
        own.iter()
            .copied()
            .chain(attached)
            .filter_map(|member| self.definition(member))
            .filter(|definition| definition.kind() == DefKind::Method)
            .map(|definition| &**definition.name())
            .collect()
    }

    /// A method written on a plain alias of `receiver` in the alias's own package: collect makes it a member
    /// of the alias, but the alias is the type it names (GRAMMAR 2.3).
    fn alias_method(&mut self, receiver: TypeId, name: &str) -> Option<DefId> {
        let krate = self.thir.krate();
        let map = self.program.crates.get(krate)?;
        let mut candidates: Vec<_> = (self.hir_of)(krate)?
            .items()
            .filter(|item| {
                matches!(&item.kind, ItemKind::Alias(alias) if alias.alias == AliasKind::Alias)
            })
            .flat_map(|item| {
                let members = map.members_of(item.def).iter();
                members.map(move |member| (*member, item.def, item.span))
            })
            .filter(|(member, _, _)| self.is_method(*member, name))
            .collect();
        candidates.sort_by_key(|(member, _, _)| *member);
        candidates
            .into_iter()
            .find(|(_, alias, span)| self.alias_target(*alias, *span) == receiver)
            .map(|(member, _, _)| member)
    }

    fn is_method(&self, member: DefId, name: &str) -> bool {
        self.definition(member).is_some_and(|definition| {
            definition.kind() == DefKind::Method && &**definition.name() == name
        })
    }

    /// Whether `def` is an associated constant.
    pub(crate) fn is_constant(&self, def: DefId) -> bool {
        matches!(
            self.item_of(def).map(|item| &item.kind),
            Some(ItemKind::Function(function))
                if function.constant || matches!(function.kind, hir::FunctionKind::Constant)
        )
    }

    pub(crate) fn definition(&self, def: DefId) -> Option<&'a Definition> {
        self.program.crates.definition(def)
    }

    /// Whether code of `from` sees something of `owner`'s package with `visibility`.
    pub(crate) fn sees(&self, from: DefId, owner: DefId, visibility: Visibility) -> bool {
        let (Some(from), Some(owner)) = (self.definition(from), self.definition(owner)) else {
            return true;
        };
        viewer(from).can_see(visibility, owner.id().krate(), owner.package())
    }

    /// Whether code of `from` may read `field` of the struct `owner` (GRAMMAR 2.6): what may assign it may
    /// read it, and only `mut(crate)` gives more than `pub` does.
    pub(crate) fn reads(&self, from: DefId, owner: DefId, field: &hir::Field) -> bool {
        self.sees(from, owner, field.visibility)
            || (field.write_visibility == Visibility::PubCrate
                && self.sees(from, owner, Visibility::PubCrate))
    }

    /// Whether code of `from` may assign `field` of the struct `owner` (GRAMMAR 2.6): its own package may,
    /// the rest of the crate with `mut(crate)`, and with `mut` whoever can read it.
    pub(crate) fn assigns(&self, from: DefId, owner: DefId, field: &hir::Field) -> bool {
        match field.write_visibility {
            Visibility::Pub => self.reads(from, owner, field),
            Visibility::PubCrate => self.sees(from, owner, Visibility::PubCrate),
            Visibility::Private | Visibility::PubThis => {
                self.sees(from, owner, Visibility::Private)
            }
        }
    }
}

/// Where the code of `definition` looks from.
fn viewer(definition: &Definition) -> Viewer {
    Viewer {
        krate: definition.id().krate(),
        package: definition.package(),
        file: definition.file(),
    }
}
