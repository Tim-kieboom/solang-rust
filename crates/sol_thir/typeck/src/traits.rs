//! Traits and impls (GRAMMAR 2.3, 5.26): what an impl has to hold, who may write it, and which method of a
//! trait a call means. A method of a trait that has a body is generic over `This`; one of an impl is generic
//! over what the impl is.

use collect::{DefId, Viewer};
use hir::{ItemKind, Resolution, TypeKind};
use resolve::{Res, Resolver, Slot};
use thir::{Type, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::Ident;

use crate::{Checker, TypeFaultKind, infer::Shape};

/// The name of the crate that may implement any trait for any type.
const STANDARD_CRATE: &str = "std";

/// What a method is written in.
#[derive(Clone, Copy)]
pub(crate) enum Container<'a> {
    Trait,
    Implementation(DefId, &'a hir::Implementation),
}

pub(crate) fn names_of(generics: &hir::Generics) -> Arr<Ident> {
    Arr::from_vec(
        generics
            .parameters
            .iter()
            .map(|parameter| parameter.name.clone())
            .collect(),
    )
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The trait or impl that the method `def` is written in.
    pub(crate) fn container(&self, def: DefId) -> Option<Container<'a>> {
        let parent = self.definition(def)?.parent()?;
        match &self.item_of(parent)?.kind {
            ItemKind::Trait(_) => Some(Container::Trait),
            ItemKind::Implementation(implementation) => {
                Some(Container::Implementation(parent, implementation))
            }
            _ => None,
        }
    }

    /// The type parameters that the signature and the body of `def` can name, by who declares them.
    pub(crate) fn scope_of(&self, def: DefId, own: &hir::Generics) -> Vec<(DefId, Arr<Ident>)> {
        let mut scope = Vec::new();
        if let Some(Container::Implementation(implementation, declaration)) = self.container(def) {
            scope.push((implementation, names_of(&declaration.generics)));
        }
        scope.push((def, names_of(own)));
        scope
    }

    /// The trait that `written` names.
    fn trait_of(&self, written: &hir::Type) -> Option<(DefId, &'a hir::Trait)> {
        let TypeKind::Path(path) = &written.kind else {
            return None;
        };
        let Resolution::Definition(def) = path.resolution else {
            return None;
        };
        if !path.tail.is_empty() || !path.generics.is_empty() {
            return None;
        }
        match &self.item_of(def)?.kind {
            ItemKind::Trait(declaration) => Some((def, declaration)),
            _ => None,
        }
    }

    /// Every impl of every crate, in definition order.
    fn implementations(&self) -> Vec<(DefId, &'a hir::Implementation)> {
        let mut found: Vec<_> = self
            .program
            .crates
            .iter()
            .filter_map(|map| (self.hir_of)(map.krate()))
            .flat_map(|hir| hir.items())
            .filter_map(|item| match &item.kind {
                ItemKind::Implementation(implementation) => Some((item.def, implementation)),
                _ => None,
            })
            .collect();
        found.sort_by_key(|(def, _)| *def);
        found
    }

    /// The type an impl is for. Its faults are those of its methods, which report them.
    fn implemented_type(&mut self, def: DefId, implementation: &hir::Implementation) -> TypeId {
        let reported = self.faults.len();
        let scope = vec![(def, names_of(&implementation.generics))];
        let receiver = self.with_parameters(scope, |checker| {
            checker.lower_type(&implementation.receiver, None)
        });
        self.faults.truncate(reported);
        receiver
    }

    fn member_named(&self, members: &[DefId], name: &str) -> Option<DefId> {
        members.iter().copied().find(|member| {
            self.definition(*member)
                .is_some_and(|definition| &**definition.name() == name)
        })
    }

    fn has_body(&self, method: DefId) -> bool {
        matches!(
            self.item_of(method).map(|item| &item.kind),
            Some(ItemKind::Function(function)) if function.body.is_some()
        )
    }

    /// Whether the name of the trait means the trait where `from` is written.
    fn in_scope(&self, from: DefId, r#trait: DefId) -> bool {
        let (Some(from), Some(found)) = (self.definition(from), self.definition(r#trait)) else {
            return false;
        };
        let viewer = Viewer {
            krate: from.id().krate(),
            package: from.package(),
            file: from.file(),
        };
        let looked_up = Resolver::new(self.program.crates).lookup_name(
            &viewer,
            Slot::Type,
            found.name(),
            from.span(),
        );
        matches!(looked_up, Ok(Some(Res::Definition(def))) if def == r#trait)
    }

    /// The methods called `name` that the traits in scope of `from` give `receiver`, one for each trait.
    pub(crate) fn trait_methods(
        &mut self,
        from: DefId,
        receiver: TypeId,
        name: &str,
    ) -> Vec<DefId> {
        let mut found: Vec<(DefId, DefId)> = Vec::new();
        for (def, implementation) in self.implementations() {
            let pattern = self.implemented_type(def, implementation);
            if !self.matches(pattern, receiver, &mut Vec::new()) {
                continue;
            }
            for written in &*implementation.traits {
                let Some((r#trait, declaration)) = self.trait_of(written) else {
                    continue;
                };
                if found.iter().any(|(it, _)| *it == r#trait) || !self.in_scope(from, r#trait) {
                    continue;
                }
                let method = self
                    .member_named(&declaration.methods, name)
                    .and_then(|method| {
                        self.member_named(&implementation.members, name)
                            .or_else(|| self.has_body(method).then_some(method))
                    });
                found.extend(method.map(|method| (r#trait, method)));
            }
        }
        found.into_iter().map(|(_, method)| method).collect()
    }

    /// Whether `concrete` is an instance of `pattern`, whose parameters stand for any one type each.
    fn matches(&self, pattern: TypeId, concrete: TypeId, bound: &mut Vec<(u32, TypeId)>) -> bool {
        if pattern == TypeId::ERROR {
            return false;
        }
        let types = self.thir.types();
        if let Type::Parameter { index, .. } = types.get(pattern) {
            return match bound.iter().find(|(it, _)| it == index) {
                Some((_, earlier)) => *earlier == concrete,
                None => {
                    bound.push((*index, concrete));
                    true
                }
            };
        }
        match (
            Shape::of(types.get(pattern)),
            Shape::of(types.get(concrete)),
        ) {
            (Some((shape, parts)), Some((other, others))) => {
                shape == other
                    && parts.len() == others.len()
                    && parts
                        .into_iter()
                        .zip(others)
                        .all(|(part, other)| self.matches(part, other, bound))
            }
            _ => pattern == concrete,
        }
    }

    /// Whether some type is an instance of both.
    fn overlaps(&self, left: TypeId, right: TypeId) -> bool {
        if left == TypeId::ERROR || right == TypeId::ERROR {
            return false;
        }
        let types = self.thir.types();
        let (a, b) = (types.get(left), types.get(right));
        if matches!(a, Type::Parameter { .. }) || matches!(b, Type::Parameter { .. }) {
            return true;
        }
        match (Shape::of(a), Shape::of(b)) {
            (Some((shape, parts)), Some((other, others))) => {
                shape == other
                    && parts.len() == others.len()
                    && parts
                        .into_iter()
                        .zip(others)
                        .all(|(part, other)| self.overlaps(part, other))
            }
            _ => left == right,
        }
    }

    /// Types the methods of a trait: what it requires, and the bodies it has.
    pub(crate) fn trait_item(&mut self, declaration: &hir::Trait, span: Span) {
        if !declaration.generics.parameters.is_empty() {
            self.unsupported::<()>("a generic trait", span);
            return;
        }
        if !declaration.supertraits.is_empty() {
            self.unsupported::<()>("a supertrait", span);
            return;
        }
        for method in &*declaration.methods {
            self.member_item(*method);
        }
    }

    /// Types an impl and checks it against its traits.
    pub(crate) fn implementation_item(
        &mut self,
        def: DefId,
        implementation: &'a hir::Implementation,
        span: Span,
    ) {
        if !implementation.associated_types.is_empty() {
            self.unsupported::<()>("an associated type", span);
        }
        let scope = vec![(def, names_of(&implementation.generics))];
        let receiver = self.with_parameters(scope, |checker| {
            checker
                .type_parameters(&implementation.generics, span)
                .map(|_| checker.lower_type(&implementation.receiver, None))
        });
        let Some(receiver) = receiver.filter(|receiver| *receiver != TypeId::ERROR) else {
            return;
        };
        for member in &*implementation.members {
            self.member_item(*member);
        }

        let mut traits = Vec::new();
        for written in &*implementation.traits {
            match self.trait_of(written) {
                Some(found) => traits.push(found),
                None => {
                    let what = "an impl of this (no trait, or one with type arguments)";
                    self.unsupported::<()>(what, written.span);
                }
            }
        }
        for &(r#trait, declaration) in &traits {
            self.orphan(r#trait, receiver, span);
            self.overlap(def, r#trait, receiver, span);
            self.implemented(implementation, declaration, receiver, span);
        }
        // a member that no trait has
        if traits.len() == implementation.traits.len() {
            for member in &*implementation.members {
                let Some(name) = self.definition(*member).map(|it| it.name().to_string()) else {
                    continue;
                };
                let declared = traits
                    .iter()
                    .any(|(_, it)| self.member_named(&it.methods, &name).is_some());
                if !declared {
                    let what = format!(
                        "a method that is not of the trait (GRAMMAR has no fault name for it): `{name}`"
                    );
                    self.unsupported::<()>(&what, span);
                }
            }
        }
    }

    /// The trait or the type has to be of this crate (GRAMMAR 2.3).
    fn orphan(&mut self, r#trait: DefId, receiver: TypeId, span: Span) {
        let krate = self.thir.krate();
        let standard = self
            .program
            .crates
            .get(krate)
            .is_some_and(|map| &**map.crate_name() == STANDARD_CRATE);
        let local_type = matches!(
            self.thir.types().get(receiver),
            Type::Named { def, .. } if def.krate() == krate
        );
        if !standard && !local_type && r#trait.krate() != krate {
            let mut writer = utils::visualize::Writer::new();
            thir::visualize::write_type(
                &mut writer,
                self.thir.types(),
                self.program.crates,
                receiver,
            );
            let receiver = writer.finish().into();
            self.report(TypeFaultKind::OrphanMethod { receiver }, span);
        }
    }

    /// One impl of a trait for a type: the later of two is the fault.
    fn overlap(&mut self, def: DefId, r#trait: DefId, receiver: TypeId, span: Span) {
        for (other, implementation) in self.implementations() {
            // one of another crate comes before all of this one
            let earlier = other.krate() != def.krate() || other < def;
            if !earlier {
                continue;
            }
            let same_trait = implementation
                .traits
                .iter()
                .any(|written| self.trait_of(written).is_some_and(|(it, _)| it == r#trait));
            if same_trait {
                let pattern = self.implemented_type(other, implementation);
                if self.overlaps(pattern, receiver) {
                    self.report(TypeFaultKind::OverlappingImpl, span);
                    return;
                }
            }
        }
    }

    /// Each method of the trait is in the impl, or has a body, and is as the trait declares it.
    fn implemented(
        &mut self,
        implementation: &hir::Implementation,
        declaration: &hir::Trait,
        receiver: TypeId,
        span: Span,
    ) {
        for &method in &*declaration.methods {
            let Some(name) = self.definition(method).map(|it| it.name().to_string()) else {
                continue;
            };
            match self.member_named(&implementation.members, &name) {
                Some(member) => self.same_signature(method, member, receiver, &name, span),
                None if self.has_body(method) => {
                    let takes_this = self
                        .signature_of(method)
                        .is_some_and(|signature| signature.this.is_some());
                    if takes_this {
                        self.field_method_clash(receiver, &name, span);
                    }
                }
                None => {
                    let name = name.into();
                    self.report(TypeFaultKind::MissingTraitMethod { name }, span);
                }
            }
        }
    }

    /// The method `member` of an impl for `receiver` is declared as `method` of its trait is.
    fn same_signature(
        &mut self,
        method: DefId,
        member: DefId,
        receiver: TypeId,
        name: &str,
        span: Span,
    ) {
        let (Some(declared), Some(written)) =
            (self.signature_of(method), self.signature_of(member))
        else {
            return;
        };
        // the parameters of the method itself, then `This`
        let own = declared.generics.len().saturating_sub(1);
        let before = written.generics.len().saturating_sub(own);
        let mut arguments: Vec<_> = written
            .generics
            .iter()
            .zip(0..)
            .skip(before)
            .map(|(name, index)| {
                let name = name.as_str().into();
                self.thir.intern(Type::Parameter { index, name })
            })
            .collect();
        arguments.push(receiver);

        let expected: Vec<_> = declared
            .this
            .iter()
            .map(|this| this.r#type)
            .chain(declared.parameters.iter().map(|parameter| parameter.r#type))
            .chain([declared.return_type])
            .map(|r#type| self.substitute(r#type, &arguments))
            .collect();
        let found: Vec<_> = written
            .this
            .iter()
            .map(|this| this.r#type)
            .chain(written.parameters.iter().map(|parameter| parameter.r#type))
            .chain([written.return_type])
            .collect();
        if declared.this.is_some() != written.this.is_some() || expected != found {
            let what = format!(
                "a method declared unlike in its trait (GRAMMAR has no fault name for it): `{name}`"
            );
            self.unsupported::<()>(&what, span);
        }
    }

    /// `r#type` with `arguments` in the place of its type parameters.
    fn substitute(&mut self, r#type: TypeId, arguments: &[TypeId]) -> TypeId {
        let types = self.thir.types();
        if let Type::Parameter { index, .. } = types.get(r#type) {
            return arguments
                .get(*index as usize)
                .copied()
                .unwrap_or(TypeId::ERROR);
        }
        let Some((shape, parts)) = Shape::of(types.get(r#type)) else {
            return r#type;
        };
        let parts = parts
            .into_iter()
            .map(|part| self.substitute(part, arguments))
            .collect();
        self.thir.intern(shape.holding(parts))
    }

    /// A field and a method of one name is a fault (GRAMMAR 5.26).
    pub(crate) fn field_method_clash(&mut self, receiver: TypeId, name: &str, span: Span) {
        let Type::Named { def, .. } = self.thir.types().get(receiver) else {
            return;
        };
        let clashes = self
            .declared_struct(*def)
            .is_some_and(|it| it.fields.iter().any(|field| field.name.as_str() == name));
        if clashes {
            let name = name.into();
            self.report(TypeFaultKind::FieldMethodClash { name }, span);
        }
    }
}
