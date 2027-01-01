//! Lifetime names and elision (GRAMMAR 3.1), checked on the types as they are written: no lifetime reaches
//! the THIR.

use ast::{ArrayKind, Lifetime, Mutable, ThisType, ViewKind};
use collect::DefId;
use hir::{
    Function, FunctionKind, Hir, Item, ItemKind, Path, Resolution, Type, TypeKind, VariantShape,
};
use utils::span::Span;

use crate::{Checker, TypeFaultKind, items::block_members};

const THIS: &str = "This";

/// What a method gets from the head of its block or impl, or from its trait.
#[derive(Debug, Default)]
struct Head<'a> {
    /// the lifetimes the head names
    lifetimes: Vec<&'a str>,
    /// whether it is of a view type, which gives it `'This`
    is_view: bool,
}

impl Head<'_> {
    fn declares(&self, name: &str) -> bool {
        name == Lifetime::STATIC || (self.is_view && name == THIS) || self.lifetimes.contains(&name)
    }
}

/// Whether `inner` is written inside `outer`.
fn holds(outer: Span, inner: Span) -> bool {
    let at = |it: utils::span::SpanLine| (it.line, it.offset);
    outer.path == inner.path && at(outer.start) <= at(inner.start) && at(inner.end) <= at(outer.end)
}

/// The types that `written` is made of. The lifetimes of a `Fn(..)` are its own, and those of the bounds of
/// a `dyn` or `impl` type are not checked yet.
pub(crate) fn parts(written: &Type) -> Vec<&Type> {
    match &written.kind {
        TypeKind::Path(path) => path.generics.iter().collect(),
        TypeKind::Bound { path, bindings } => path
            .generics
            .iter()
            .chain(bindings.iter().map(|binding| &binding.r#type))
            .collect(),
        TypeKind::Ref { inner, .. }
        | TypeKind::View { inner, .. }
        | TypeKind::Pointer(inner)
        | TypeKind::Weak(inner)
        | TypeKind::Optional(inner) => vec![inner],
        TypeKind::Array { element, .. } => vec![element],
        TypeKind::Tuple(items) => items.iter().collect(),
        TypeKind::NamedTuple(fields) => fields.iter().map(|field| &field.r#type).collect(),
        TypeKind::Function { .. }
        | TypeKind::Dyn(_)
        | TypeKind::Opaque(_)
        | TypeKind::Infer
        | TypeKind::Error => Vec::new(),
    }
}

/// Calls `visit` for each place in `written` that has a lifetime, with `None` where it is left out.
fn places<'a>(written: &'a Type, visit: &mut impl FnMut(Option<&'a Lifetime>, Span)) {
    let mut place = |lifetime: Option<&'a Lifetime>| match lifetime {
        Some(lifetime) if !lifetime.is_anonymous() => visit(Some(lifetime), lifetime.name.span),
        _ => visit(None, written.span),
    };
    match &written.kind {
        TypeKind::Ref { lifetime, .. } => place(lifetime.as_ref()),
        TypeKind::Array {
            kind: ArrayKind::RefSlice | ArrayKind::MutRefSlice,
            lifetime,
            ..
        } => place(lifetime.as_ref()),
        TypeKind::View { lifetimes, .. } if lifetimes.is_empty() => place(None),
        TypeKind::View { lifetimes, .. } => lifetimes.iter().for_each(|it| place(Some(it))),
        _ => (),
    }
    for part in parts(written) {
        places(part, visit);
    }
}

/// Whether a `&mut` of the view's lifetime refers to something that holds that lifetime again. `own` says
/// whether a written lifetime, or none, is that of the view.
fn mutably_borrows_itself(written: &Type, own: &impl Fn(Option<&Lifetime>) -> bool) -> bool {
    let borrowed = match &written.kind {
        TypeKind::Ref {
            mutable: Mutable::Mut,
            lifetime,
            inner,
        } => Some((lifetime, inner)),
        TypeKind::Array {
            kind: ArrayKind::MutRefSlice,
            lifetime,
            element,
            ..
        } => Some((lifetime, element)),
        _ => None,
    };
    if let Some((lifetime, pointee)) = borrowed
        && own(lifetime.as_ref())
    {
        let mut holds = false;
        places(pointee, &mut |lifetime, _| holds |= own(lifetime));
        if holds {
            return true;
        }
    }
    parts(written)
        .into_iter()
        .any(|part| mutably_borrows_itself(part, own))
}

/// The lifetimes a signature writes, each with how often and where first.
#[derive(Debug, Default)]
struct Named<'a> {
    uses: Vec<(&'a str, usize, Span)>,
}

impl<'a> Named<'a> {
    fn add(&mut self, lifetime: &'a Lifetime) {
        if lifetime.is_static() || lifetime.is_anonymous() {
            return;
        }
        let name = lifetime.name.as_str();
        match self.uses.iter_mut().find(|(used, ..)| *used == name) {
            Some((_, count, _)) => *count += 1,
            None => self.uses.push((name, 1, lifetime.name.span)),
        }
    }

    fn add_all(&mut self, written: &'a Type) {
        places(written, &mut |lifetime, _| {
            if let Some(lifetime) = lifetime {
                self.add(lifetime);
            }
        });
    }
}

/// The lifetimes of the parameters, the return type and the bounds of `function`.
fn signature_names(function: &Function) -> Named<'_> {
    let mut named = Named::default();
    if let FunctionKind::Method { this, .. } = &function.kind
        && let Some(lifetime) = &this.lifetime
    {
        named.add(lifetime);
    }
    for parameter in &*function.parameters {
        named.add_all(&parameter.r#type);
    }
    named.add_all(&function.return_type);
    for generic in &*function.generics.parameters {
        for bound in &*generic.bounds {
            named.add_all(bound);
        }
        generic
            .lifetime_bounds
            .iter()
            .for_each(|lifetime| named.add(lifetime));
    }
    // `where 'b: 'a`
    for bound in &*function.generics.lifetimes {
        if !bound.outlives.is_empty() {
            named.add(&bound.lifetime);
            bound.outlives.iter().for_each(|it| named.add(it));
        }
    }
    named
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a Hir>,
{
    /// How many lifetimes `def` takes after its `&`; `None` when it is no view type. A view that names none
    /// has one.
    pub(crate) fn view_lifetimes(&self, def: DefId) -> Option<usize> {
        let (view, generics) = match &self.item_of(def)?.kind {
            ItemKind::Struct(declaration) => (declaration.view, &declaration.generics),
            ItemKind::Enum(declaration) => (declaration.view, &declaration.generics),
            ItemKind::Alias(alias) => (alias.view, &alias.generics),
            _ => return None,
        };
        (view == ViewKind::View).then(|| generics.lifetimes.len().max(1))
    }

    /// [`Checker::view_lifetimes`] of what a path names.
    pub(crate) fn lifetimes_of_path(&self, path: &Path) -> Option<usize> {
        match path.resolution {
            Resolution::Definition(def) if path.tail.is_empty() => self.view_lifetimes(def),
            _ => None,
        }
    }

    /// The lifetimes that a body of `def` can name: those of its signature and of the head around it.
    pub(crate) fn body_lifetimes(&self, def: DefId) -> Vec<&'a str> {
        let Some(item) = self.item_of(def) else {
            return Vec::new();
        };
        let ItemKind::Function(function) = &item.kind else {
            return Vec::new();
        };
        let head = self.head_of(def, function);
        let mut names = head.lifetimes;
        names.extend(head.is_view.then_some(THIS));
        names.extend(
            signature_names(function)
                .uses
                .iter()
                .map(|(name, ..)| *name),
        );
        names
    }

    /// Reports the `lifetimes` that are not among `known` in a type written in a body.
    pub(crate) fn undeclared_in_body(&mut self, written: &Type, known: &[&str]) {
        let mut unknown = Vec::new();
        places(written, &mut |lifetime, span| {
            if let Some(lifetime) = lifetime
                && !lifetime.is_static()
                && !known.contains(&lifetime.name.as_str())
            {
                unknown.push((lifetime.name.as_str(), span));
            }
        });
        for (name, span) in unknown {
            self.report(
                TypeFaultKind::UndeclaredLifetime { name: name.into() },
                span,
            );
        }
    }

    /// Checks the lifetimes of every declaration and signature of the crate.
    pub(crate) fn lifetime_syntax(&mut self, hir: &'a Hir) {
        let members: Vec<DefId> = block_members(hir.items()).collect();
        let mut items: Vec<&Item> = hir
            .items()
            .filter(|item| !members.contains(&item.def))
            .collect();
        items.sort_by_key(|item| item.def);

        for item in items {
            match &item.kind {
                ItemKind::Struct(declaration) => {
                    let fields = declaration.fields.iter().map(|field| &field.r#type);
                    self.declared_lifetimes(item, fields.collect());
                }
                ItemKind::Enum(declaration) => {
                    let payloads =
                        declaration
                            .variants
                            .iter()
                            .flat_map(|variant| match &variant.shape {
                                VariantShape::Unit => Vec::new(),
                                VariantShape::Tuple(items) => {
                                    items.iter().map(|item| &item.r#type).collect()
                                }
                                VariantShape::Named(fields) => {
                                    fields.iter().map(|field| &field.r#type).collect()
                                }
                            });
                    self.declared_lifetimes(item, payloads.collect());
                }
                ItemKind::Alias(alias) => self.declared_lifetimes(item, vec![&alias.r#type]),
                ItemKind::Trait(declaration) => {
                    for &method in &*declaration.methods {
                        self.signature_lifetimes(method);
                    }
                }
                ItemKind::Implementation(implementation) => {
                    self.head_marker(&implementation.receiver);
                    let head = self.implementation_head(implementation);
                    for associated in &*implementation.associated_types {
                        self.undeclared_in_body(&associated.r#type, &{
                            let mut known = head.lifetimes.clone();
                            known.extend(head.is_view.then_some(THIS));
                            known
                        });
                    }
                    for &method in &*implementation.members {
                        self.signature_lifetimes(method);
                    }
                }
                ItemKind::Function(_) => self.signature_lifetimes(item.def),
                // a global is checked like a body, and the value of a constant is `'static`
                ItemKind::Global(_) | ItemKind::Error => (),
            }
        }
    }

    /// The lifetimes of the fields or payloads of a type.
    fn declared_lifetimes(&mut self, item: &'a Item, written: Vec<&'a Type>) {
        let (view, declared) = match &item.kind {
            ItemKind::Struct(declaration) => (declaration.view, &declaration.generics.lifetimes),
            ItemKind::Enum(declaration) => (declaration.view, &declaration.generics.lifetimes),
            ItemKind::Alias(alias) => (alias.view, &alias.generics.lifetimes),
            _ => return,
        };
        // with several, a lifetime that is left out could be any of them
        let elided_is_known = view == ViewKind::View && declared.len() <= 1;
        // whether an alias of a reference needs the `&` is a design question in TODO.md
        let may_elide = elided_is_known || matches!(item.kind, ItemKind::Alias(_));

        let mut used = Vec::new();
        let mut unknown = Vec::new();
        let mut missing = None;
        for r#type in &written {
            places(r#type, &mut |lifetime, span| match lifetime {
                None if !may_elide => _ = missing.get_or_insert(span),
                None => used.extend(declared.first().map(|it| it.lifetime.name.as_str())),
                Some(lifetime) if lifetime.is_static() => (),
                Some(lifetime) => {
                    let name = lifetime.name.as_str();
                    match declared.iter().any(|it| it.lifetime.name.as_str() == name) {
                        true => used.push(name),
                        false => unknown.push((name, span)),
                    }
                }
            });
        }
        if let Some(span) = missing {
            self.report(TypeFaultKind::MissingLifetime, span);
        }
        for (name, span) in unknown {
            self.report(
                TypeFaultKind::UndeclaredLifetime { name: name.into() },
                span,
            );
        }
        for parameter in &**declared {
            let name = parameter.lifetime.name.as_str();
            if !used.contains(&name) {
                let kind = TypeFaultKind::UnusedLifetime { name: name.into() };
                self.report(kind, parameter.lifetime.name.span);
            }
        }

        let own = |lifetime: Option<&Lifetime>| {
            lifetime.is_none_or(|lifetime| {
                declared
                    .iter()
                    .any(|it| it.lifetime.name.as_str() == lifetime.name.as_str())
            })
        };
        if elided_is_known
            && written
                .iter()
                .any(|r#type| mutably_borrows_itself(r#type, &own))
        {
            self.report(TypeFaultKind::MutBorrowsView, item.span);
        }
    }

    /// A block or impl head names its type: with its lifetimes, `Pair&['a, 'b]`, or without the `&`.
    fn head_marker(&mut self, receiver: &'a Type) {
        let TypeKind::View { inner, lifetimes } = &receiver.kind else {
            return;
        };
        let expected = match &inner.kind {
            TypeKind::Path(path) => self.lifetimes_of_path(path),
            _ => None,
        };
        let kind = match expected {
            _ if lifetimes.is_empty() => TypeFaultKind::ViewMarkerOnName,
            None => TypeFaultKind::NotAView,
            Some(expected) if expected != lifetimes.len() => TypeFaultKind::LifetimeCount {
                expected,
                found: lifetimes.len(),
            },
            Some(_) => return,
        };
        // every method of a block has the head of it
        let reported = self
            .faults
            .iter()
            .any(|fault| fault.span == receiver.span && fault.kind == kind);
        if !reported {
            self.report(kind, receiver.span);
        }
    }

    pub(crate) fn is_view_head(&self, receiver: &Type) -> bool {
        match &receiver.kind {
            TypeKind::View { inner, .. } => self.is_view_head(inner),
            TypeKind::Path(path) => self.lifetimes_of_path(path).is_some(),
            _ => false,
        }
    }

    fn implementation_head(&self, implementation: &'a hir::Implementation) -> Head<'a> {
        let mut named = Named::default();
        named.add_all(&implementation.receiver);
        implementation
            .traits
            .iter()
            .for_each(|written| named.add_all(written));
        let mut lifetimes: Vec<_> = named.uses.iter().map(|(name, ..)| *name).collect();
        lifetimes.extend(
            implementation
                .generics
                .lifetimes
                .iter()
                .map(|it| it.lifetime.name.as_str()),
        );
        Head {
            lifetimes,
            is_view: self.is_view_head(&implementation.receiver),
        }
    }

    /// The lifetimes of the type in whose trailing block `def` is written: the block, and the impls in it, see
    /// those of the declaration.
    pub(crate) fn declaration_lifetimes(&self, def: DefId) -> Vec<&'a str> {
        let Some(member) = self.item_of(def).map(|item| item.span) else {
            return Vec::new();
        };
        let mut outer = self.definition(def).and_then(|it| it.parent());
        while let Some(parent) = outer {
            let declaration = self.item_of(parent).and_then(|item| match &item.kind {
                ItemKind::Struct(declaration) => Some((item.span, &declaration.generics)),
                ItemKind::Enum(declaration) => Some((item.span, &declaration.generics)),
                _ => None,
            });
            let Some((span, generics)) = declaration else {
                outer = self.definition(parent).and_then(|it| it.parent());
                continue;
            };
            // a block written apart from the declaration has only what its head names
            if !holds(span, member) {
                break;
            }
            return generics
                .lifetimes
                .iter()
                .map(|it| it.lifetime.name.as_str())
                .collect();
        }
        Vec::new()
    }

    fn head_of(&self, def: DefId, function: &'a Function) -> Head<'a> {
        let container = self
            .definition(def)
            .and_then(|definition| definition.parent())
            .and_then(|parent| self.item_of(parent));
        let mut head = match container.map(|item| &item.kind) {
            Some(ItemKind::Implementation(implementation)) => {
                self.implementation_head(implementation)
            }
            Some(ItemKind::Trait(declaration)) => Head {
                lifetimes: declaration
                    .generics
                    .lifetimes
                    .iter()
                    .map(|it| it.lifetime.name.as_str())
                    .collect(),
                is_view: false,
            },
            _ => match &function.kind {
                FunctionKind::Method { r#type, .. } | FunctionKind::Cast { r#type } => {
                    let mut named = Named::default();
                    named.add_all(r#type);
                    Head {
                        lifetimes: named.uses.iter().map(|(name, ..)| *name).collect(),
                        is_view: self.is_view_head(r#type),
                    }
                }
                _ => Head::default(),
            },
        };
        head.lifetimes.extend(self.declaration_lifetimes(def));
        head
    }

    /// The lifetimes of the signature of the function or method `def`, and the elision of its result.
    fn signature_lifetimes(&mut self, def: DefId) {
        let Some(item) = self.item_of(def) else {
            return;
        };
        let ItemKind::Function(function) = &item.kind else {
            return;
        };
        // what a constant holds is `'static`
        if matches!(function.kind, FunctionKind::Constant) {
            return;
        }
        if let FunctionKind::Method { r#type, .. } = &function.kind {
            self.head_marker(r#type);
        }
        let head = self.head_of(def, function);

        for (name, count, span) in signature_names(function).uses {
            if head.declares(name) {
                continue;
            }
            let name: Box<str> = name.into();
            if &*name == THIS {
                self.report(TypeFaultKind::UndeclaredLifetime { name }, span);
            } else if count == 1 {
                self.report(TypeFaultKind::SingleUseLifetime { name }, span);
            }
        }

        if self.input_lifetimes(function, &head) > 0 {
            return;
        }
        let mut elided = None;
        places(&function.return_type, &mut |lifetime, span| {
            if lifetime.is_none() {
                elided.get_or_insert(span);
            }
        });
        if let Some(span) = elided {
            self.report(TypeFaultKind::MissingLifetime, span);
        }
    }

    /// How many lifetimes the parameters of `function` bring, `this` among them: a result can borrow only
    /// when there is one.
    fn input_lifetimes(&self, function: &'a Function, head: &Head<'_>) -> usize {
        let mut inputs = 0;
        if let FunctionKind::Method { this, .. } = &function.kind
            && this.ty != ThisType::NONE
            && (this.ty.contains(ThisType::HAS_REF) || head.is_view)
        {
            inputs += 1;
        }
        for parameter in &*function.parameters {
            places(&parameter.r#type, &mut |_, _| inputs += 1);
            // `This` of a view holds its lifetime
            if let TypeKind::Path(path) = &parameter.r#type.kind
                && path.resolution == Resolution::ThisType
                && head.is_view
            {
                inputs += 1;
            }
        }
        inputs
    }
}
