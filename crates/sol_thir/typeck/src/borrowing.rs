//! What the result of a function, and what is behind its `&mut` parameters, can borrow from each parameter
//! (GRAMMAR 3.1): read off the lifetimes of the signature, written or elided, since none reaches the THIR.
//!
//! A *carrier* is what brings borrowed data: a lifetime, or a type that holds what it holds (a type parameter,
//! `This` of a trait). Data flows from a parameter to the result, or behind a `&mut`, when one of its
//! carriers is one of those there, or outlives one.

use crate::lifetimes::parts;
use ast::{AliasKind, ArrayKind, CrateId, Lifetime, Mutable, ThisType};
use collect::DefId;
use hir::{
    AssociatedType, Function, FunctionKind, Hir, ItemKind, Resolution, Type, TypeKind, VariantShape,
};
use thir::{ArgumentBorrows, Borrowing, LifetimeSources, Sink};
use utils::collections::array::Arr;

use crate::Checker;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Carrier<'a> {
    Static,
    Named(&'a str),
    /// a lifetime that is left out in a parameter: each is one of its own
    Fresh(usize),
    Generic(DefId, u32),
    This,
}

impl Carrier<'_> {
    fn is_lifetime(self) -> bool {
        matches!(self, Self::Static | Self::Named(_) | Self::Fresh(_))
    }
}

/// How many aliases that name each other are followed.
const DEEPEST_ALIAS: usize = 16;

/// The `'This` of a view type.
const VIEW: Carrier<'static> = Carrier::Named("This");

/// The signature cannot be read: it has a `dyn`, `impl`, `Fn(..)` or alias in it.
struct Unknown;

/// What a parameter brings: for the reference it is, and for what is inside.
#[derive(Default)]
struct Input<'a> {
    reference: Option<Carrier<'a>>,
    inner: Vec<Carrier<'a>>,
    mutable: bool,
}

struct Reader<'a, 'c, F: Fn(CrateId) -> Option<&'a Hir>> {
    checker: &'c Checker<'a, F>,
    /// what `This` holds in this block
    this: Vec<Carrier<'a>>,
    /// whether a `Cell` is reached through a value of `This`
    this_holds_cell: bool,
    /// the associated types that the impl gives, which `This.Item` stands for
    associated: &'a [AssociatedType],
    fresh: usize,
    /// how many aliases are being read into each other
    aliases: usize,
}

impl<'a, F> Reader<'a, '_, F>
where
    F: Fn(CrateId) -> Option<&'a Hir>,
{
    fn lifetime(
        &mut self,
        written: Option<&'a Lifetime>,
        elided: Option<&[Carrier<'a>]>,
        into: &mut Vec<Carrier<'a>>,
    ) {
        match written.filter(|lifetime| !lifetime.is_anonymous()) {
            Some(lifetime) if lifetime.is_static() => into.push(Carrier::Static),
            Some(lifetime) => into.push(Carrier::Named(lifetime.name.as_str())),
            None => match elided {
                Some(carriers) => into.extend_from_slice(carriers),
                None => {
                    self.fresh += 1;
                    into.push(Carrier::Fresh(self.fresh));
                }
            },
        }
    }

    /// Adds the carriers of `written`. `elided` is what a lifetime that is left out stands for in a result.
    fn carriers(
        &mut self,
        written: &'a Type,
        elided: Option<&[Carrier<'a>]>,
        into: &mut Vec<Carrier<'a>>,
    ) -> Result<(), Unknown> {
        match &written.kind {
            TypeKind::Ref {
                lifetime, inner, ..
            } => {
                self.lifetime(lifetime.as_ref(), elided, into);
                self.carriers(inner, elided, into)?;
            }
            TypeKind::Array {
                kind,
                lifetime,
                element,
                ..
            } => {
                if matches!(kind, ArrayKind::RefSlice | ArrayKind::MutRefSlice) {
                    self.lifetime(lifetime.as_ref(), elided, into);
                }
                self.carriers(element, elided, into)?;
            }
            TypeKind::View { inner, lifetimes } => {
                if lifetimes.is_empty() {
                    self.lifetime(None, elided, into);
                }
                for lifetime in &**lifetimes {
                    self.lifetime(Some(lifetime), elided, into);
                }
                self.carriers(inner, elided, into)?;
            }
            TypeKind::Path(path) => {
                if path.resolution == Resolution::ThisType
                    && let [segment] = &*path.tail
                    && let Some(associated) = self
                        .associated
                        .iter()
                        .find(|it| it.name.as_str() == segment.name.as_str())
                    // one that names another is taken for what `This` holds
                    && !matches!(&associated.r#type.kind, TypeKind::Path(path) if path.resolution == Resolution::ThisType)
                {
                    return self.carriers(&associated.r#type, elided, into);
                }
                match path.resolution {
                    Resolution::Generic { owner, index } => {
                        into.push(Carrier::Generic(owner, index));
                    }
                    Resolution::ThisType => into.extend_from_slice(&self.this),
                    Resolution::Definition(def) => self.alias_carriers(def, elided, into)?,
                    _ => (),
                }
                for generic in &*path.generics {
                    self.carriers(generic, elided, into)?;
                }
            }
            TypeKind::Pointer(inner) | TypeKind::Weak(inner) | TypeKind::Optional(inner) => {
                self.carriers(inner, elided, into)?;
            }
            TypeKind::Tuple(items) => {
                for item in &**items {
                    self.carriers(item, elided, into)?;
                }
            }
            TypeKind::NamedTuple(fields) => {
                for field in &**fields {
                    self.carriers(&field.r#type, elided, into)?;
                }
            }
            TypeKind::Bound { .. }
            | TypeKind::Function { .. }
            | TypeKind::Dyn(_)
            | TypeKind::Opaque(_) => return Err(Unknown),
            TypeKind::Infer | TypeKind::Error => (),
        }
        Ok(())
    }

    /// Adds the carriers of what `def` names, when it is an alias. A `distinct` type is one of its own, which
    /// says what it holds where it is written.
    fn alias_carriers(
        &mut self,
        def: DefId,
        elided: Option<&[Carrier<'a>]>,
        into: &mut Vec<Carrier<'a>>,
    ) -> Result<(), Unknown> {
        let Some(ItemKind::Alias(alias)) = self.checker.item_of(def).map(|item| &item.kind) else {
            return Ok(());
        };
        if alias.alias == AliasKind::Distinct {
            return Ok(());
        }
        // the parameters of a generic alias would have to be replaced by what is written for them; and aliases
        // that name each other have no end
        if !alias.generics.parameters.is_empty() || self.aliases >= DEEPEST_ALIAS {
            return Err(Unknown);
        }
        self.aliases += 1;
        let read = self.carriers(&alias.r#type, elided, into);
        self.aliases -= 1;
        read
    }

    /// Whether a `Cell` is reached through a value of the written type, which is then written through a `&`.
    fn holds_cell(&self, written: &Type, seen: &mut Vec<DefId>) -> bool {
        if let TypeKind::Path(path) = &written.kind {
            match path.resolution {
                Resolution::Definition(def) if self.definition_holds_cell(def, seen) => {
                    return true;
                }
                Resolution::ThisType if self.this_holds_cell => return true,
                _ => (),
            }
        }
        parts(written)
            .into_iter()
            .any(|part| self.holds_cell(part, seen))
    }

    fn definition_holds_cell(&self, def: DefId, seen: &mut Vec<DefId>) -> bool {
        if Some(def) == self.checker.language.cell {
            return true;
        }
        if seen.contains(&def) {
            return false;
        }
        seen.push(def);
        match self.checker.item_of(def).map(|item| &item.kind) {
            Some(ItemKind::Struct(structure)) => structure
                .fields
                .iter()
                .any(|field| self.holds_cell(&field.r#type, seen)),
            Some(ItemKind::Enum(enumeration)) => {
                enumeration
                    .variants
                    .iter()
                    .any(|variant| match &variant.shape {
                        VariantShape::Unit => false,
                        VariantShape::Tuple(items) => {
                            items.iter().any(|it| self.holds_cell(&it.r#type, seen))
                        }
                        VariantShape::Named(fields) => {
                            fields.iter().any(|it| self.holds_cell(&it.r#type, seen))
                        }
                    })
            }
            Some(ItemKind::Alias(alias)) => self.holds_cell(&alias.r#type, seen),
            _ => false,
        }
    }

    fn parameter(&mut self, written: &'a Type) -> Result<Input<'a>, Unknown> {
        let mut input = Input::default();
        match &written.kind {
            TypeKind::Ref {
                mutable,
                lifetime,
                inner,
            } => {
                let mut outer = Vec::new();
                self.lifetime(lifetime.as_ref(), None, &mut outer);
                input.reference = outer.pop();
                input.mutable = mutable.is_mut() || self.holds_cell(inner, &mut Vec::new());
                self.carriers(inner, None, &mut input.inner)?;
            }
            TypeKind::Array {
                kind: kind @ (ArrayKind::RefSlice | ArrayKind::MutRefSlice),
                lifetime,
                element,
                ..
            } => {
                let mut outer = Vec::new();
                self.lifetime(lifetime.as_ref(), None, &mut outer);
                input.reference = outer.pop();
                input.mutable =
                    *kind == ArrayKind::MutRefSlice || self.holds_cell(element, &mut Vec::new());
                self.carriers(element, None, &mut input.inner)?;
            }
            _ => {
                input.mutable = self.holds_cell(written, &mut Vec::new());
                self.carriers(written, None, &mut input.inner)?;
            }
        }
        Ok(input)
    }
}

/// Whether `from` is, or outlives, `to`, by the bounds and by what a reference says of what is in it.
fn reaches<'a>(
    outlives: &[(Carrier<'a>, Carrier<'a>)],
    from: Carrier<'a>,
    to: Carrier<'a>,
) -> bool {
    let mut seen = vec![from];
    let mut position = 0;
    while position < seen.len() {
        let longer = seen[position];
        position += 1;
        for &(_, shorter) in outlives.iter().filter(|(it, _)| *it == longer) {
            if !seen.contains(&shorter) {
                seen.push(shorter);
            }
        }
    }
    // `'static` outlives everything
    seen.contains(&to) || seen.contains(&Carrier::Static) && to != Carrier::Static
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(CrateId) -> Option<&'a Hir>,
{
    /// The borrows of the function or method `def`, `this` being the first parameter. `None` when the
    /// signature cannot be read, which a caller takes as anything borrowing from anything.
    pub(crate) fn borrowing_of(&self, def: DefId, function: &'a Function) -> Option<Borrowing> {
        self.read_borrowing(def, function).ok()
    }

    fn read_borrowing(&self, def: DefId, function: &'a Function) -> Result<Borrowing, Unknown> {
        let mut reader = Reader {
            checker: self,
            this: Vec::new(),
            this_holds_cell: false,
            associated: &[],
            fresh: 0,
            aliases: 0,
        };
        let mut outlives = Vec::new();
        let container = self
            .definition(def)
            .and_then(|definition| definition.parent())
            .and_then(|parent| self.item_of(parent));

        if let Some(ItemKind::Implementation(implementation)) = container.map(|item| &item.kind) {
            reader.associated = &implementation.associated_types;
        }

        // what `This` holds: what the head of the block or impl names
        let receiver = match container.map(|item| &item.kind) {
            Some(ItemKind::Implementation(implementation)) => Some(&implementation.receiver),
            _ => match &function.kind {
                FunctionKind::Method { r#type, .. } => Some(r#type),
                _ => None,
            },
        };
        let mut this = Vec::new();
        if let Some(receiver) = receiver {
            let view = [VIEW];
            reader.carriers(receiver, Some(&view), &mut this)?;
            reader.this_holds_cell = reader.holds_cell(receiver, &mut Vec::new());
            // a head can leave out the `&` of a view type
            if self.is_view_head(receiver) && !this.contains(&VIEW) {
                this.push(VIEW);
            }
        }
        // in a trailing block `This` holds what the declaration names, which is not the `'This` of the head
        let declared = self.declaration_lifetimes(def);
        if !declared.is_empty() {
            this.retain(|&carrier| carrier != VIEW);
            this.extend(declared.iter().copied().map(Carrier::Named));
        }
        if let Some(ItemKind::Trait(declaration)) = container.map(|item| &item.kind) {
            let owner = container.map_or(def, |item| item.def);
            this.push(Carrier::This);
            this.extend(
                (0..declaration.generics.parameters.len())
                    .map(|index| Carrier::Generic(owner, index as u32)),
            );
        }
        reader.this.clone_from(&this);

        let mut inputs = Vec::new();
        let mut this_elided = None;
        if let FunctionKind::Method { this: written, .. } = &function.kind
            && written.ty != ThisType::NONE
        {
            let mut input = Input {
                inner: this.clone(),
                ..Input::default()
            };
            if written.ty.contains(ThisType::HAS_REF) {
                let mut outer = Vec::new();
                reader.lifetime(written.lifetime.as_ref(), None, &mut outer);
                input.reference = outer.pop();
                input.mutable = written.ty.as_mutable() == Mutable::Mut || reader.this_holds_cell;
                this_elided = input.reference.map(|carrier| vec![carrier]);
            } else if this.contains(&VIEW) {
                this_elided = Some(vec![VIEW]);
            }
            inputs.push(input);
        }
        for parameter in &*function.parameters {
            inputs.push(reader.parameter(&parameter.r#type)?);
        }

        // elision: from `this`, else from every lifetime that comes in
        let elided = this_elided.unwrap_or_else(|| {
            inputs
                .iter()
                .flat_map(|input| input.reference.iter().chain(&input.inner))
                .copied()
                .filter(|carrier| carrier.is_lifetime())
                .collect()
        });
        let mut result = Vec::new();
        reader.carriers(&function.return_type, Some(&elided), &mut result)?;

        for input in &inputs {
            if let Some(outer) = input.reference {
                outlives.extend(input.inner.iter().map(|&inner| (inner, outer)));
            }
        }
        let carrier = |lifetime: &'a Lifetime| match lifetime.is_static() {
            true => Carrier::Static,
            false => Carrier::Named(lifetime.name.as_str()),
        };
        for bound in &*function.generics.lifetimes {
            let longer = carrier(&bound.lifetime);
            outlives.extend(bound.outlives.iter().map(|it| (longer, carrier(it))));
        }
        for (index, generic) in function.generics.parameters.iter().enumerate() {
            let longer = Carrier::Generic(def, index as u32);
            // what a closure gives may be what it holds, or what it was given
            for bound in &*generic.bounds {
                let TypeKind::Function {
                    parameters,
                    return_type,
                    ..
                } = &bound.kind
                else {
                    continue;
                };
                let mut given = vec![longer];
                for parameter in &**parameters {
                    reader.carriers(parameter, Some(&elided), &mut given)?;
                }
                let mut gives = Vec::new();
                if let Some(return_type) = return_type {
                    reader.carriers(return_type, Some(&elided), &mut gives)?;
                }
                outlives.extend(
                    given
                        .iter()
                        .flat_map(|&from| gives.iter().map(move |&to| (from, to))),
                );
            }
            outlives.extend(
                generic
                    .lifetime_bounds
                    .iter()
                    .map(|it| (longer, carrier(it))),
            );
        }

        let sinks = |sources: &[Carrier<'a>], position: usize| {
            let flows = |targets: &[Carrier<'a>]| {
                sources
                    .iter()
                    .any(|&from| targets.iter().any(|&to| reaches(&outlives, from, to)))
            };
            let mut sinks = Vec::new();
            if flows(&result) {
                sinks.push(Sink::Result);
            }
            for (into, input) in inputs.iter().enumerate() {
                if input.mutable && into != position && flows(&input.inner) {
                    sinks.push(Sink::Argument(into));
                }
            }
            if flows(&[Carrier::Static]) {
                sinks.push(Sink::Static);
            }
            Arr::from_vec(sinks)
        };
        // a `This` with several lifetimes keeps what each of them borrows apart
        let lifetimes: Vec<_> = match declared.len() {
            0 | 1 => Vec::new(),
            _ => declared.iter().map(|name| Carrier::Named(name)).collect(),
        };
        let takes_this = matches!(
            &function.kind,
            FunctionKind::Method { this, .. } if this.ty != ThisType::NONE
        );
        let arguments: Vec<_> = inputs
            .iter()
            .enumerate()
            .map(|(position, input)| ArgumentBorrows {
                reference: input.reference.map(|outer| sinks(&[outer], position)),
                inner: sinks(&input.inner, position),
                lifetimes: Arr::from_vec(match takes_this && position == 0 {
                    true => lifetimes
                        .iter()
                        .map(|&from| result.iter().any(|&to| reaches(&outlives, from, to)))
                        .collect(),
                    false => Vec::new(),
                }),
            })
            .collect();
        let returns_this = matches!(
            &function.return_type.kind,
            TypeKind::Path(path) if path.resolution == Resolution::ThisType && path.tail.is_empty()
        );
        let result_lifetimes: Vec<_> = lifetimes
            .iter()
            .filter(|_| returns_this)
            .map(|&into| {
                let sources = inputs.iter().map(|input| LifetimeSources {
                    reference: input
                        .reference
                        .is_some_and(|from| reaches(&outlives, from, into)),
                    inner: input
                        .inner
                        .iter()
                        .any(|&from| reaches(&outlives, from, into)),
                });
                Arr::from_vec(sources.collect())
            })
            .collect();
        Ok(Borrowing {
            arguments: Arr::from_vec(arguments),
            result_lifetimes: Arr::from_vec(result_lifetimes),
        })
    }
}
