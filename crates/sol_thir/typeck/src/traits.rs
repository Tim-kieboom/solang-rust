//! Traits and impls (GRAMMAR 2.3, 5.26): what an impl has to hold, who may write it, and which method of a
//! trait a call means. A method of a trait that has a body is generic over `This`; one of an impl is generic
//! over what the impl is.

use std::collections::HashMap;
use std::rc::Rc;

use collect::{DefId, Viewer};
use faults::Faultable;
use hir::{ItemKind, Resolution, TypeKind};
use resolve::{Res, Resolver, Slot};
use thir::{Type, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::Span,
};
use vocab::{Ident, InternalType};

use crate::items::TypeDefaults;
use crate::{Checker, STANDARD_CRATE, TypeFault, TypeFaultKind, infer::Shape};

/// Impls, in definition order, each with its `DefId`.
pub(crate) type Impls<'a> = Rc<[(DefId, &'a hir::Implementation)]>;

/// Every impl of every crate, gathered once, by what trait queries ask for (Y6).
pub(crate) struct ImplIndex<'a> {
    all: Impls<'a>,
    /// the impls that name each trait among their traits
    by_trait: HashMap<DefId, Impls<'a>>,
    /// the impls that name a trait with a method of each name
    by_method: HashMap<Box<str>, Impls<'a>>,
}

/// What a method is written in.
#[derive(Clone, Copy)]
pub(crate) enum Container<'a> {
    Trait(DefId),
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
            ItemKind::Trait(_) => Some(Container::Trait(parent)),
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
        if let Some(Container::Trait(r#trait)) = self.container(def)
            && self.is_generic_trait(r#trait)
            && let Some(ItemKind::Trait(declaration)) = self.item_of(r#trait).map(|it| &it.kind)
        {
            // the parameters without a name and `This` take the places in between, under no owner a path can
            // name
            let between = self.opaque_parameters(def) + 1;
            let name = Ident::new(&mut SharedStrFactory::default(), "This", Span::new_error());
            scope.push((def, Arr::from_vec(vec![name; between])));
            scope.push((r#trait, names_of(&declaration.generics)));
        }
        scope
    }

    /// The trait that `written` names.
    pub(crate) fn trait_of(&self, written: &hir::Type) -> Option<(DefId, &'a hir::Trait)> {
        let TypeKind::Path(path) = &written.kind else {
            return None;
        };
        let Resolution::Definition(def) = path.resolution else {
            return None;
        };
        let declaration = match &self.item_of(def)?.kind {
            ItemKind::Trait(declaration) => declaration,
            _ => return None,
        };
        // arguments that stand for `This` are what leaving them out means
        let fits = match self.is_generic_trait(def) {
            true => path.generics.len() <= declaration.generics.parameters.len(),
            false => path.generics.iter().all(|it| self.stands_for_this(it)),
        };
        (path.tail.is_empty() && fits).then_some((def, declaration))
    }

    /// Whether the trait `def` has a type parameter that is not `This` when left out. One whose parameters are
    /// all `= This` is typed as if it had none.
    pub(crate) fn is_generic_trait(&self, def: DefId) -> bool {
        let Some(ItemKind::Trait(declaration)) = self.item_of(def).map(|it| &it.kind) else {
            return false;
        };
        !declaration.generics.parameters.is_empty()
    }

    /// The type arguments that `written`, a generic trait named for the type `this`, gives it: those written,
    /// then the defaults. Empty for any other trait.
    pub(crate) fn trait_arguments(&mut self, written: &hir::Type, this: TypeId) -> Vec<TypeId> {
        let Some((def, declaration)) = self.trait_of(written) else {
            return Vec::new();
        };
        let TypeKind::Path(path) = &written.kind else {
            return Vec::new();
        };
        if !self.is_generic_trait(def) {
            return Vec::new();
        }
        let parameters = &declaration.generics.parameters;
        let mut arguments = Vec::with_capacity(parameters.len());
        for (at, parameter) in parameters.iter().enumerate() {
            let argument = match (path.generics.get(at), &parameter.default) {
                (Some(given), _) => self.lower_type(given, Some(this)),
                (None, Some(default)) => self.lower_type(default, Some(this)),
                (None, None) => {
                    let (expected, found) = (parameters.len(), path.generics.len());
                    let kind = TypeFaultKind::TypeArgumentCount { expected, found };
                    self.report(kind, written.span);
                    TypeId::ERROR
                }
            };
            arguments.push(argument);
        }
        arguments
    }

    /// The arguments of the generic traits among `written`, the bounds of the type parameter at `index`, which
    /// `This` in a default of the trait stands for.
    pub(crate) fn bound_arguments(
        &mut self,
        written: &[hir::Type],
        index: usize,
        name: &Ident,
    ) -> Arr<(DefId, Arr<TypeId>)> {
        let this = self.thir.intern(Type::Parameter {
            index: index as u32,
            name: name.str.clone(),
        });
        let found = written
            .iter()
            .filter_map(|bound| {
                let (def, _) = self.trait_of(bound)?;
                self.is_generic_trait(def)
                    .then(|| (def, Arr::from_vec(self.trait_arguments(bound, this))))
            })
            .collect();
        Arr::from_vec(found)
    }

    /// `This`, or a type parameter of a trait that is `This` unless an impl says otherwise.
    fn stands_for_this(&self, written: &hir::Type) -> bool {
        let TypeKind::Path(path) = &written.kind else {
            return false;
        };
        if !path.tail.is_empty() {
            return false;
        }
        match path.resolution {
            Resolution::ThisType => true,
            Resolution::Generic { owner, index } => self.is_this_parameter(owner, index),
            _ => false,
        }
    }

    /// Whether the parameter at `index` of the trait `owner` is declared `= This`.
    pub(crate) fn is_this_parameter(&self, owner: DefId, index: u32) -> bool {
        if self.is_generic_trait(owner) {
            return false;
        }
        let Some(ItemKind::Trait(declaration)) = self.item_of(owner).map(|it| &it.kind) else {
            return false;
        };
        declaration
            .generics
            .parameters
            .get(index as usize)
            .and_then(|parameter| parameter.default.as_ref())
            .is_some_and(|default| {
                matches!(&default.kind, TypeKind::Path(path) if path.resolution == Resolution::ThisType)
            })
    }

    /// Every impl of every crate, in definition order.
    pub(crate) fn implementations(&self) -> Impls<'a> {
        self.visited(self.impl_index().all.clone())
    }

    /// The impls that name `r#trait` among their traits, in definition order.
    pub(crate) fn implementations_of(&self, r#trait: DefId) -> Impls<'a> {
        let found = self.impl_index().by_trait.get(&r#trait).cloned();
        self.visited(found.unwrap_or_else(|| Rc::new([])))
    }

    /// The impls that name a trait with a method called `name`, in definition order.
    fn implementations_with(&self, name: &str) -> Impls<'a> {
        let found = self.impl_index().by_method.get(name).cloned();
        self.visited(found.unwrap_or_else(|| Rc::new([])))
    }

    /// Counts the impls that a query is about to look at.
    fn visited(&self, impls: Impls<'a>) -> Impls<'a> {
        self.impls_visited
            .set(self.impls_visited.get() + impls.len() as u64);
        impls
    }

    /// The index of the impls, gathered from the HIR the first time it is asked for; gathering it asks no
    /// trait query.
    fn impl_index(&self) -> &ImplIndex<'a> {
        self.impl_index.get_or_init(|| {
            let mut all: Vec<_> = self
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
            all.sort_by_key(|(def, _)| *def);
            let mut by_trait: HashMap<DefId, Vec<_>> = HashMap::new();
            let mut by_method: HashMap<Box<str>, Vec<_>> = HashMap::new();
            for &(def, implementation) in &all {
                let mut traits = Vec::new();
                let mut names: Vec<Box<str>> = Vec::new();
                for written in &*implementation.traits {
                    let Some((r#trait, declaration)) = self.trait_of(written) else {
                        continue;
                    };
                    if !traits.contains(&r#trait) {
                        traits.push(r#trait);
                    }
                    for &method in &*declaration.methods {
                        let Some(definition) = self.definition(method) else {
                            continue;
                        };
                        let name: &str = definition.name();
                        if !names.iter().any(|it| **it == *name) {
                            names.push(name.into());
                        }
                    }
                }
                for r#trait in traits {
                    by_trait
                        .entry(r#trait)
                        .or_default()
                        .push((def, implementation));
                }
                for name in names {
                    by_method
                        .entry(name)
                        .or_default()
                        .push((def, implementation));
                }
            }
            ImplIndex {
                all: all.into(),
                by_trait: by_trait
                    .into_iter()
                    .map(|(key, it)| (key, it.into()))
                    .collect(),
                by_method: by_method
                    .into_iter()
                    .map(|(key, it)| (key, it.into()))
                    .collect(),
            }
        })
    }

    /// The type an impl is for. Its faults are those of its methods, which report them.
    pub(crate) fn implemented_type(
        &mut self,
        def: DefId,
        implementation: &hir::Implementation,
    ) -> TypeId {
        // the scope is the impl's own, so that this is the same wherever it is asked for
        if let Some(&receiver) = self.implemented.get(&def) {
            return receiver;
        }
        let reported = self.faults.len();
        let scope = vec![(def, names_of(&implementation.generics))];
        let receiver = self.with_parameters(scope, |checker| {
            checker.lower_head(&implementation.receiver, None)
        });
        self.faults.truncate(reported);
        self.implemented.insert(def, receiver);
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
    pub(crate) fn in_scope(&self, from: DefId, at: Span, r#trait: DefId) -> bool {
        let (Some(from), Some(found)) = (self.definition(from), self.definition(r#trait)) else {
            return false;
        };
        let viewer = Viewer {
            krate: from.id().krate(),
            package: from.package(),
            file: from.file(),
        };
        let mut resolver = Resolver::new(self.program.crates);
        // a trait that a body imports is in scope there
        if let Some(map) = self.program.crates.get(viewer.krate) {
            for record in map.imports_around(at) {
                resolver.enter_block(std::slice::from_ref(record));
            }
        }
        let looked_up = resolver.lookup_name(&viewer, Slot::Type, found.name(), from.span());
        matches!(looked_up, Ok(Some(Res::Definition(def))) if def == r#trait)
    }

    /// The trait or impl around what is typed.
    fn surrounding(&self) -> Option<Container<'a>> {
        let (def, _) = self.scope.last()?;
        self.container(*def)
            .or_else(|| match &self.item_of(*def)?.kind {
                ItemKind::Trait(_) => Some(Container::Trait(*def)),
                ItemKind::Implementation(implementation) => {
                    Some(Container::Implementation(*def, implementation))
                }
                _ => None,
            })
    }

    /// `This.Name`, or `T.Name` for a type parameter: an associated type of one of its traits.
    pub(crate) fn associated_type(
        &mut self,
        path: &hir::Path,
        name: &Ident,
        this: Option<TypeId>,
    ) -> TypeId {
        let (base, traits) = match path.resolution {
            Resolution::Generic { owner, index } => {
                let mut head = path.clone();
                head.tail = Arr::new();
                let written = hir::Type::new(TypeKind::Path(head), path.span);
                let base = self.lower_type(&written, this);
                let traits = self
                    .item_of(owner)
                    .and_then(|item| match &item.kind {
                        ItemKind::Function(function) => Some(&function.generics),
                        ItemKind::Implementation(implementation) => Some(&implementation.generics),
                        _ => None,
                    })
                    .and_then(|generics| generics.parameters.get(index as usize))
                    .map(|parameter| self.bounds_of(&parameter.bounds).traits.to_vec())
                    .unwrap_or_default();
                (base, traits)
            }
            _ => {
                let Some(this) = this else {
                    return self.unsupported_type("an associated type here", path.span);
                };
                let traits = match self.surrounding() {
                    Some(Container::Trait(r#trait)) => vec![r#trait],
                    Some(Container::Implementation(_, implementation)) => implementation
                        .traits
                        .iter()
                        .filter_map(|written| self.trait_of(written).map(|(def, _)| def))
                        .collect(),
                    None => Vec::new(),
                };
                (this, traits)
            }
        };
        if base == TypeId::ERROR {
            return TypeId::ERROR;
        }

        let found: Vec<DefId> = self
            .with_supertraits(&traits)
            .into_iter()
            .filter_map(|r#trait| match &self.item_of(r#trait)?.kind {
                ItemKind::Trait(declaration) => declaration
                    .associated_types
                    .iter()
                    .find(|associated| associated.name.as_str() == name.as_str()),
                _ => None,
            })
            .map(|associated| associated.def)
            .collect();
        match *found {
            [associated] => {
                let r#type = self.thir.intern(Type::Associated { base, associated });
                self.normalize(r#type)
            }
            [] => {
                let name = name.as_str().into();
                let on = self.type_name(base).into();
                self.report(TypeFaultKind::UnknownItem { name, on }, path.span);
                TypeId::ERROR
            }
            _ => self.unsupported_type("an associated type that two traits declare", path.span),
        }
    }

    /// `r#type`, when it is an associated type of a type that an impl is for, as what the impl gives.
    pub(crate) fn normalize(&mut self, r#type: TypeId) -> TypeId {
        // one that is given in terms of itself
        const DEPTH_LIMIT: usize = 32;
        let Type::Associated { base, associated } = self.thir.types().get(r#type) else {
            return r#type;
        };
        let (base, associated) = (*base, *associated);
        if let Type::Dyn {
            associated: fixed, ..
        }
        | Type::Opaque {
            associated: fixed, ..
        } = self.thir.types().get(base)
        {
            let fixed = fixed.iter().find(|(it, _)| *it == associated);
            return fixed.map_or(r#type, |(_, given)| *given);
        }
        if matches!(self.thir.types().get(base), Type::Parameter { .. })
            || self.normalizing >= DEPTH_LIMIT
        {
            return r#type;
        }
        let Some(name) = self.definition(associated).map(|it| it.name().to_string()) else {
            return r#type;
        };
        let r#trait = self.definition(associated).and_then(|it| it.parent());

        let impls = match r#trait {
            Some(r#trait) => self.implementations_of(r#trait),
            None => self.implementations(),
        };
        for &(def, implementation) in impls.iter() {
            let of_trait = implementation
                .traits
                .iter()
                .any(|written| self.trait_of(written).map(|(it, _)| it) == r#trait);
            let Some(given) = implementation
                .associated_types
                .iter()
                .find(|given| given.name.as_str() == name)
                .filter(|_| of_trait)
            else {
                continue;
            };
            let pattern = self.implemented_type(def, implementation);
            let mut bound = Vec::new();
            if !self.matches(pattern, base, &mut bound) {
                continue;
            }
            self.normalizing += 1;
            let given = self.given_type(def, implementation, &given.r#type, pattern);
            let mut arguments = vec![TypeId::ERROR; implementation.generics.parameters.len()];
            for (index, argument) in bound {
                if let Some(slot) = arguments.get_mut(index as usize) {
                    *slot = argument;
                }
            }
            let given = self.substitute(given, &arguments);
            self.normalizing -= 1;
            return given;
        }
        r#type
    }

    /// The type an impl for `receiver` writes for an associated type. Its faults are reported at the impl.
    fn given_type(
        &mut self,
        def: DefId,
        implementation: &hir::Implementation,
        written: &hir::Type,
        receiver: TypeId,
    ) -> TypeId {
        let reported = self.faults.len();
        let scope = vec![(def, names_of(&implementation.generics))];
        let given =
            self.with_parameters(scope, |checker| checker.lower_type(written, Some(receiver)));
        self.faults.truncate(reported);
        given
    }

    /// Reports a supertrait of `r#trait` that `receiver` lacks, with the bounds the impl itself has.
    fn supertraits_implemented(
        &mut self,
        implementation: &hir::Implementation,
        receiver: TypeId,
        r#trait: DefId,
        span: Span,
    ) {
        let bounds = self.parameter_bounds(&implementation.generics).into();
        let outer = std::mem::replace(&mut self.bounds, bounds);
        for supertrait in self.with_supertraits(&[r#trait]).into_iter().skip(1) {
            if !self.satisfies(receiver, supertrait) {
                let name = self.name_of(supertrait);
                let r#type = self.type_name(receiver).into();
                self.report(TypeFaultKind::BoundNotMet { name, r#type }, span);
            }
        }
        self.bounds = outer;
    }

    /// `traits` and their supertraits, each once.
    pub(crate) fn with_supertraits(&self, traits: &[DefId]) -> Vec<DefId> {
        let mut found = traits.to_vec();
        let mut next = 0;
        while let Some(&r#trait) = found.get(next) {
            next += 1;
            let Some(ItemKind::Trait(declaration)) = self.item_of(r#trait).map(|it| &it.kind)
            else {
                continue;
            };
            for written in &*declaration.supertraits {
                if let Some((supertrait, _)) = self.trait_of(written)
                    && !found.contains(&supertrait)
                {
                    found.push(supertrait);
                }
            }
        }
        found
    }

    /// The methods called `name` that the bounds of the type parameter `index` give, one for each trait.
    pub(crate) fn bound_methods(&self, index: u32, name: &str) -> Vec<DefId> {
        let Some(bounds) = self.bounds.get(index as usize) else {
            return Vec::new();
        };
        self.with_supertraits(&bounds.traits)
            .into_iter()
            .filter_map(|r#trait| match &self.item_of(r#trait)?.kind {
                ItemKind::Trait(declaration) => self.member_named(&declaration.methods, name),
                _ => None,
            })
            .collect()
    }

    /// The methods called `name` that the bounds of the `impl` result of `function` give.
    pub(crate) fn opaque_methods(&self, function: DefId, name: &str) -> Vec<DefId> {
        let Some(bounds) = self.opaques.get(&function) else {
            return Vec::new();
        };
        bounds
            .traits
            .iter()
            .flat_map(|&r#trait| self.trait_members(r#trait, name))
            .collect()
    }

    /// The methods called `name` of `r#trait` and its supertraits.
    pub(crate) fn trait_members(&self, r#trait: DefId, name: &str) -> Vec<DefId> {
        self.with_supertraits(&[r#trait])
            .into_iter()
            .filter_map(|r#trait| match &self.item_of(r#trait)?.kind {
                ItemKind::Trait(declaration) => self.member_named(&declaration.methods, name),
                _ => None,
            })
            .collect()
    }

    /// Records the `E` of a `main` that returns `Res<none, E>` with an `E` that shows (GRAMMAR 5.19).
    pub(crate) fn main_result(&mut self) {
        let Some(main) = self.language.main else {
            return;
        };
        let Some(thir::Item::Function(signature)) = self.thir.item(main) else {
            return;
        };
        let Type::Named { def, arguments } = self.thir.types().get(signature.return_type) else {
            return;
        };
        let (Some(result), Some(display)) = (self.language.result, self.language.display) else {
            return;
        };
        let (def, ok, error) = (*def, arguments.first(), arguments.get(1));
        let (Some(&ok), Some(&error)) = (ok, error) else {
            return;
        };
        let nothing = Type::Primitive(InternalType::None);
        if def == result && *self.thir.types().get(ok) == nothing && self.satisfies(error, display)
        {
            self.thir.set_main_error(error);
        }
    }

    /// Whether `r#type` implements `r#trait`: a bound says so, or an impl.
    pub(crate) fn satisfies(&mut self, r#type: TypeId, r#trait: DefId) -> bool {
        if let Some(&known) = self.satisfied.get(&(r#type, r#trait)) {
            return known;
        }
        // an answer found while a type is taken to have a trait holds only under that: it is not kept
        let outermost = self.assumed.is_empty();
        let answer = self.satisfies_anew(r#type, r#trait);
        if outermost && self.is_settled(r#type) {
            self.satisfied.insert((r#type, r#trait), answer);
        }
        answer
    }

    /// Whether the answers about `r#type` are the same wherever they are asked: it names no type parameter,
    /// whose bounds are those of the body that asks, and no closure, which is made while a body is typed.
    pub(crate) fn is_settled(&self, r#type: TypeId) -> bool {
        match self.thir.types().get(r#type) {
            Type::Parameter { .. }
            | Type::Associated { .. }
            | Type::Counted { .. }
            | Type::Opaque { .. } => false,
            Type::Named { def, arguments } => {
                self.item_of(*def).is_some()
                    && !matches!(self.thir.item(*def), Some(thir::Item::Closure(_)))
                    && arguments.iter().all(|&it| self.is_settled(it))
            }
            Type::Reference { inner, .. } | Type::Pointer(inner) => self.is_settled(*inner),
            Type::Array { element, .. } => self.is_settled(*element),
            Type::Tuple(parts) => parts.iter().all(|&it| self.is_settled(it)),
            Type::Dyn { associated, .. } => associated.iter().all(|&(_, it)| self.is_settled(it)),
            Type::Primitive(_) | Type::Length(_) | Type::Limited { .. } | Type::Error => true,
        }
    }

    /// [`Checker::satisfies`], without the answers kept.
    fn satisfies_anew(&mut self, r#type: TypeId, r#trait: DefId) -> bool {
        if r#type == TypeId::ERROR {
            return true;
        }
        // `AutoClone` has `Clone` as its supertrait, so what has the one has both
        if [self.language.auto_clone, self.language.clone].contains(&Some(r#trait))
            && self.copies_by_itself(r#type)
        {
            return true;
        }
        // `&T` has the `Display` and the `Debug` of `T`, and no other trait of it (GRAMMAR 5.1)
        if let Type::Reference {
            mutable: ast::Mutable::Immut,
            inner,
        } = *self.thir.types().get(r#type)
            && [self.language.display, self.language.debug].contains(&Some(r#trait))
            && self.satisfies(inner, r#trait)
        {
            return true;
        }
        if let Type::Dyn { r#trait: of, .. } = self.thir.types().get(r#type) {
            let of = *of;
            if self.with_supertraits(&[of]).contains(&r#trait) {
                return true;
            }
        }
        if let Type::Parameter { index, .. } = self.thir.types().get(r#type)
            && let Some(bounds) = self.bounds.get(*index as usize)
            && self.with_supertraits(&bounds.traits).contains(&r#trait)
        {
            return true;
        }
        if let Type::Opaque { function, .. } = self.thir.types().get(r#type)
            && let Some(bounds) = self.opaques.get(function)
            && self.with_supertraits(&bounds.traits).contains(&r#trait)
        {
            return true;
        }
        self.implementations_of(r#trait)
            .iter()
            .any(|&(def, implementation)| {
                implementation
                    .traits
                    .iter()
                    .any(|written| self.trait_of(written).is_some_and(|(it, _)| it == r#trait))
                    && self.applies(def, implementation, r#type)
            })
            || self.implicitly(r#type, r#trait)
    }

    /// Whether `r#type` implements `r#trait` with the type arguments `arguments`.
    pub(crate) fn satisfies_with(
        &mut self,
        r#type: TypeId,
        r#trait: DefId,
        arguments: &[TypeId],
    ) -> bool {
        // what is asked with the defaults is what the implicit impls give too
        let defaults = arguments.iter().all(|&argument| argument == r#type);
        if r#type == TypeId::ERROR || defaults && self.satisfies(r#type, r#trait) {
            return true;
        }
        if let Type::Parameter { index, .. } = self.thir.types().get(r#type) {
            let bounds = self.bounds.get(*index as usize);
            return bounds.is_some_and(|it| {
                // a bound that says nothing about the arguments has the defaults
                let asked = it.arguments_of(r#trait);
                it.traits.contains(&r#trait) && (asked.is_empty() || asked == arguments)
            });
        }
        for &(def, implementation) in self.implementations_of(r#trait).iter() {
            for written in &*implementation.traits {
                if self.trait_of(written).is_none_or(|(it, _)| it != r#trait) {
                    continue;
                }
                let receiver = self.implemented_type(def, implementation);
                let given = self.arguments_in_impl(def, implementation, written, receiver);
                let mut bound = Vec::new();
                if self.matches(receiver, r#type, &mut bound)
                    && given.len() == arguments.len()
                    && given
                        .iter()
                        .zip(arguments)
                        .all(|(&given, &asked)| self.matches(given, asked, &mut bound))
                {
                    return true;
                }
            }
        }
        false
    }

    /// The trait arguments that `written`, a trait of the impl `def` for `receiver`, gives it. Its faults are
    /// reported at the impl.
    pub(crate) fn arguments_in_impl(
        &mut self,
        def: DefId,
        implementation: &hir::Implementation,
        written: &hir::Type,
        receiver: TypeId,
    ) -> Vec<TypeId> {
        let reported = self.faults.len();
        let scope = vec![(def, names_of(&implementation.generics))];
        let arguments =
            self.with_parameters(scope, |checker| checker.trait_arguments(written, receiver));
        self.faults.truncate(reported);
        arguments
    }

    /// How many parameters of the function `def` are `impl Trait`, each a type parameter without a name.
    pub(crate) fn opaque_parameters(&self, def: DefId) -> usize {
        match self.item_of(def).map(|item| &item.kind) {
            Some(ItemKind::Function(declared)) => declared
                .parameters
                .iter()
                .filter(|parameter| matches!(parameter.r#type.kind, TypeKind::Opaque(_)))
                .count(),
            _ => 0,
        }
    }

    /// Whether an impl of `r#trait` names `r#type`.
    pub(crate) fn has_written_impl(&mut self, r#type: TypeId, r#trait: DefId) -> bool {
        self.implementations_of(r#trait)
            .iter()
            .any(|&(def, implementation)| {
                implementation
                    .traits
                    .iter()
                    .any(|written| self.trait_of(written).is_some_and(|(it, _)| it == r#trait))
                    && self.applies(def, implementation, r#type)
            })
    }

    /// Whether the impl is for `r#type`.
    fn applies(
        &mut self,
        def: DefId,
        implementation: &hir::Implementation,
        r#type: TypeId,
    ) -> bool {
        let pattern = self.implemented_type(def, implementation);
        self.matches(pattern, r#type, &mut Vec::new())
    }

    /// The methods called `name` that the traits in scope of `from` give `receiver`, one for each trait.
    pub(crate) fn trait_methods(
        &mut self,
        from: DefId,
        at: Span,
        receiver: TypeId,
        name: &str,
    ) -> Vec<DefId> {
        let mut found: Vec<(DefId, DefId)> = Vec::new();
        // an impl of no trait with a method of that name has nothing to give
        for &(def, implementation) in self.implementations_with(name).iter() {
            if !self.applies(def, implementation, receiver) {
                continue;
            }
            for written in &*implementation.traits {
                let Some((r#trait, declaration)) = self.trait_of(written) else {
                    continue;
                };
                if found.iter().any(|(it, _)| *it == r#trait) || !self.in_scope(from, at, r#trait) {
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
        // the implicit traits are always in scope (GRAMMAR 5.26)
        for r#trait in self.implicit_traits() {
            if found.iter().any(|(it, _)| *it == r#trait) || !self.implicitly(receiver, r#trait) {
                continue;
            }
            let Some(ItemKind::Trait(declaration)) = self.item_of(r#trait).map(|item| &item.kind)
            else {
                continue;
            };
            let method = self
                .member_named(&declaration.methods, name)
                .filter(|&method| self.has_body(method));
            found.extend(method.map(|method| (r#trait, method)));
        }
        found.into_iter().map(|(_, method)| method).collect()
    }

    /// What the impl of `r#trait` that fits `receiver` gives for the method `name`.
    pub(crate) fn impl_method(
        &mut self,
        receiver: TypeId,
        r#trait: DefId,
        name: &str,
    ) -> Option<DefId> {
        for &(def, implementation) in self.implementations_of(r#trait).iter() {
            let of_it = implementation
                .traits
                .iter()
                .any(|written| self.trait_of(written).is_some_and(|(it, _)| it == r#trait));
            if of_it && self.applies(def, implementation, receiver) {
                return self.member_named(&implementation.members, name);
            }
        }
        None
    }

    /// Whether `concrete` is an instance of `pattern`, whose parameters stand for any one type each.
    pub(crate) fn matches(
        &mut self,
        pattern: TypeId,
        concrete: TypeId,
        bound: &mut Vec<(u32, TypeId)>,
    ) -> bool {
        if pattern == TypeId::ERROR {
            return false;
        }
        let types = self.thir.types();
        // `[N]T` against an array of some length, which `N` stands for then
        if let Type::Counted { length, element } = *types.get(pattern)
            && let Type::Array {
                kind: ast::ArrayKind::Fixed(count),
                element: held,
            } = *types.get(concrete)
        {
            let count = self.thir.intern(Type::Length(count));
            return self.matches(length, count, bound) && self.matches(element, held, bound);
        }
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
    pub(crate) fn trait_item(&mut self, def: DefId, declaration: &hir::Trait, span: Span) {
        // the only type parameters yet are those that are `This`, as no impl can give another type
        let parameters = 0..declaration.generics.parameters.len() as u32;
        if !self.is_generic_trait(def)
            && !{ parameters }.all(|index| self.is_this_parameter(def, index))
        {
            self.unsupported::<()>("a generic trait", span);
            return;
        }
        if let Some(written) = declaration
            .supertraits
            .iter()
            .find(|written| self.trait_of(written).is_none())
        {
            self.unsupported::<()>(
                "a supertrait that is no trait without arguments",
                written.span,
            );
            return;
        }
        for associated in &*declaration.associated_types {
            if let Some(default) = &associated.default {
                self.report(TypeFaultKind::AssocTypeDefault, default.span);
            }
            if let Some(bound) = associated.bounds.first() {
                self.unsupported::<()>("a bound on an associated type", bound.span);
            }
        }
        for method in &*declaration.methods {
            self.member_item(*method);
            self.unsized_by_value(*method);
        }
    }

    /// Types an impl and checks it against its traits.
    pub(crate) fn implementation_item(
        &mut self,
        def: DefId,
        implementation: &'a hir::Implementation,
        span: Span,
    ) {
        let scope = vec![(def, names_of(&implementation.generics))];
        let receiver = self.with_parameters(scope, |checker| {
            checker
                .type_parameters(&implementation.generics, TypeDefaults::Refused, span)
                .map(|_| checker.lower_head(&implementation.receiver, None))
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
        let mut methods = Vec::new();
        let mut trait_arguments = Vec::new();
        for &(r#trait, declaration) in &traits {
            // what is at fault with this trait is marked at its name in the impl
            let written_trait = implementation
                .traits
                .iter()
                .find(|written| self.trait_of(written).is_some_and(|(it, _)| it == r#trait));
            let span = written_trait.map_or(span, |written| written.span);
            let scope = vec![(def, names_of(&implementation.generics))];
            let arguments = match written_trait {
                Some(written) => self
                    .with_parameters(scope, |checker| checker.trait_arguments(written, receiver)),
                None => Vec::new(),
            };
            self.supertraits_implemented(implementation, receiver, r#trait, span);
            for &method in &*declaration.methods {
                let written = self
                    .definition(method)
                    .and_then(|it| self.member_named(&implementation.members, it.name()));
                methods.extend(written.map(|written| (method, written)));
                if !arguments.is_empty() {
                    trait_arguments.push((method, Arr::from_vec(arguments.clone())));
                }
            }
            self.parts_derive(implementation, receiver, r#trait, span);
            if Some(r#trait) == self.language.auto_clone {
                self.parts_copy(implementation, receiver, span);
                if self.has_drop(receiver) {
                    let r#type = self.type_name(receiver).into();
                    self.report(TypeFaultKind::DropAutoClone { r#type }, span);
                }
            }
            self.orphan(r#trait, receiver, span);
            self.overlap(def, r#trait, receiver, &arguments, span);
            self.implemented(implementation, declaration, receiver, &arguments, span);
        }
        let associated_types = self.associated_types(def, implementation, &traits, receiver, span);
        self.thir.insert_implementation(thir::Implementation {
            receiver,
            parameters: implementation.generics.parameters.len(),
            methods: Arr::from_vec(methods),
            trait_arguments: Arr::from_vec(trait_arguments),
            associated_types: Arr::from_vec(associated_types),
        });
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
                    let name = name.into();
                    let at = self.member_name_span(*member).unwrap_or(span);
                    self.report(TypeFaultKind::UnknownTraitItem { name }, at);
                }
            }
        }
    }

    /// Where the name of the function `member` is written.
    fn member_name_span(&self, member: DefId) -> Option<Span> {
        match &self.item_of(member)?.kind {
            ItemKind::Function(function) => Some(function.name.span),
            _ => None,
        }
    }

    /// The associated types of an impl: each that its traits declare, and no other.
    fn associated_types(
        &mut self,
        def: DefId,
        implementation: &hir::Implementation,
        traits: &[(DefId, &hir::Trait)],
        receiver: TypeId,
        span: Span,
    ) -> Vec<(DefId, TypeId)> {
        let mut given = Vec::new();
        for written in &*implementation.associated_types {
            let scope = vec![(def, names_of(&implementation.generics))];
            let r#type = self.with_parameters(scope, |checker| {
                checker.lower_type(&written.r#type, Some(receiver))
            });
            let declared = traits.iter().find_map(|(_, declaration)| {
                declaration
                    .associated_types
                    .iter()
                    .find(|associated| associated.name.as_str() == written.name.as_str())
            });
            match declared {
                Some(declared) => given.push((declared.def, r#type)),
                None => {
                    let name = written.name.as_str().into();
                    self.report(TypeFaultKind::UnknownTraitItem { name }, written.name.span);
                }
            }
        }
        for (_, declaration) in traits {
            for declared in &*declaration.associated_types {
                let found = implementation
                    .associated_types
                    .iter()
                    .any(|written| written.name.as_str() == declared.name.as_str());
                if !found {
                    let name = declared.name.as_str().into();
                    self.report(TypeFaultKind::MissingTraitItem { name }, span);
                }
            }
        }
        given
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
            let receiver = self.type_name(receiver).into();
            self.report(TypeFaultKind::OrphanMethod { receiver }, span);
        }
    }

    /// One impl of a trait for a type: the later of two is the fault.
    fn overlap(
        &mut self,
        def: DefId,
        r#trait: DefId,
        receiver: TypeId,
        arguments: &[TypeId],
        span: Span,
    ) {
        for &(other, implementation) in self.implementations_of(r#trait).iter() {
            // one of another crate comes before all of this one
            let earlier = other.krate() != def.krate() || other < def;
            if !earlier {
                continue;
            }
            let written = implementation
                .traits
                .iter()
                .find(|written| self.trait_of(written).is_some_and(|(it, _)| it == r#trait));
            if let Some(written) = written {
                let pattern = self.implemented_type(other, implementation);
                let others = self.arguments_in_impl(other, implementation, written, pattern);
                let same_arguments = others
                    .iter()
                    .zip(arguments)
                    .all(|(&other, &given)| self.overlaps(other, given));
                if same_arguments && self.overlaps(pattern, receiver) {
                    let fault = TypeFault::new_error(TypeFaultKind::OverlappingImpl, span)
                        .with_label(written.span, "the other impl is here");
                    self.faults.push(fault);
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
        arguments: &[TypeId],
        span: Span,
    ) {
        for &method in &*declaration.methods {
            let Some(name) = self.definition(method).map(|it| it.name().to_string()) else {
                continue;
            };
            match self.member_named(&implementation.members, &name) {
                Some(member) => {
                    let at = self.member_name_span(member).unwrap_or(span);
                    self.same_signature(method, member, (receiver, arguments), &name, at);
                }
                None if self.has_body(method) => (),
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
        (receiver, of_trait): (TypeId, &[TypeId]),
        name: &str,
        span: Span,
    ) {
        let (Some(declared), Some(written)) =
            (self.signature_of(method), self.signature_of(member))
        else {
            return;
        };
        if self.is_constant(method) != self.is_constant(member) {
            let name = name.into();
            self.report(TypeFaultKind::TraitItemMismatch { name }, span);
            return;
        }
        // the parameters of the method itself, then `This`, then those of the trait
        let own = declared.generics.len().saturating_sub(1 + of_trait.len());
        let before = written.generics.len().saturating_sub(own);
        let mut arguments: Vec<_> = written
            .generics
            .iter()
            .zip(0..)
            .skip(before)
            .map(|(name, index)| {
                let name = name.str.clone();
                self.thir.intern(Type::Parameter { index, name })
            })
            .collect();
        arguments.push(receiver);
        arguments.extend_from_slice(of_trait);

        // what the trait leaves to the impl is one type there, with the bounds
        let mut found_result = Some(written.return_type);
        let mut expected_result = Some(declared.return_type);
        if self.is_left_to_impls(declared.return_type) {
            let declared = self.substitute(declared.return_type, &arguments);
            if self.fills(declared, written.return_type) {
                (expected_result, found_result) = (None, None);
            }
        }
        let expected: Vec<_> = declared
            .this
            .iter()
            .map(|this| this.r#type)
            .chain(declared.parameters.iter().map(|parameter| parameter.r#type))
            .chain(expected_result)
            .map(|r#type| self.substitute(r#type, &arguments))
            .collect();
        let found: Vec<_> = written
            .this
            .iter()
            .map(|this| this.r#type)
            .chain(written.parameters.iter().map(|parameter| parameter.r#type))
            .chain(found_result)
            .collect();
        // an `unsafe` method called through a safe one would need no block
        if declared.safety != written.safety
            || declared.this.is_some() != written.this.is_some()
            || expected != found
        {
            let name = name.into();
            self.report(TypeFaultKind::TraitItemMismatch { name }, span);
        }
    }

    /// `r#type` with `arguments` in the place of its type parameters.
    pub(crate) fn substitute(&mut self, r#type: TypeId, arguments: &[TypeId]) -> TypeId {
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
        let r#type = self.thir.intern(shape.holding(parts));
        self.normalize(r#type)
    }
}
