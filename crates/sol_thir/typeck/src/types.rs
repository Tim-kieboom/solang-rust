//! A type as written, in the HIR, to the type it is, in the THIR.

use crate::items::TypeDefaults;
use crate::{Checker, TypeFaultKind, traits::names_of};
use ast::{AliasKind, ArrayKind, Mutable, ViewKind};
use collect::DefId;
use hir::{ItemKind, Path, Resolution, TypeKind};
use thir::{Type, TypeId};
use utils::{collections::array::Arr, span::Span};

/// How far the target of an alias is worked out.
pub(crate) enum AliasState {
    /// asked for and not done yet: asking again is a cycle
    Resolving,
    Done(TypeId),
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The type `written` stands for. `this` is what `This` means here.
    pub(crate) fn lower_type(&mut self, written: &hir::Type, this: Option<TypeId>) -> TypeId {
        let lowered = match &written.kind {
            TypeKind::Path(path) => {
                if self.lifetimes_of_path(path).is_some() {
                    self.report(TypeFaultKind::MissingViewMarker, written.span);
                }
                return self.path_type(path, this);
            }
            TypeKind::Ref { mutable, inner, .. } => Type::Reference {
                mutable: *mutable,
                inner: match &inner.kind {
                    TypeKind::Dyn(bounds) => self.object_type(bounds, this, inner.span),
                    _ => self.lower_type(inner, this),
                },
            },
            TypeKind::Pointer(inner) if matches!(inner.kind, TypeKind::Dyn(_)) => {
                return self.unsupported_type("`*dyn`, which needs a heap,", written.span);
            }
            TypeKind::Pointer(inner) => Type::Pointer(self.lower_type(inner, this)),
            TypeKind::Tuple(items) => Type::Tuple(Arr::from_vec(
                items
                    .iter()
                    .map(|item| self.lower_type(item, this))
                    .collect(),
            )),
            TypeKind::Array {
                kind: ArrayKind::Inferred,
                ..
            } => return self.unsupported_type("`[_]` in a signature", written.span),
            // `[&]T` and `[&mut]T` are `&[..]T` and `&mut [..]T` (GRAMMAR 3.3)
            TypeKind::Array {
                kind: kind @ (ArrayKind::RefSlice | ArrayKind::MutRefSlice),
                element,
                ..
            } => {
                let element = self.lower_type(element, this);
                let inner = self.thir.intern(Type::Array {
                    kind: ArrayKind::Unsized,
                    element,
                });
                let mutable = match kind {
                    ArrayKind::MutRefSlice => Mutable::Mut,
                    _ => Mutable::Immut,
                };
                Type::Reference { mutable, inner }
            }
            TypeKind::Array {
                length: Some(length),
                element,
                ..
            } => {
                let element = self.lower_type(element, this);
                if let Some(parameter) = self.length_parameter(*length, this) {
                    return self.thir.intern(Type::Counted {
                        length: parameter,
                        element,
                    });
                }
                let Some(length) = self.array_length(*length) else {
                    return TypeId::ERROR;
                };
                Type::Array {
                    kind: ArrayKind::Fixed(length),
                    element,
                }
            }
            TypeKind::Array { kind, element, .. } => {
                let element = self.lower_type(element, this);
                match (kind, self.language.dyn_array) {
                    // the growable array is a struct of `std`
                    (ArrayKind::Dynamic, Some(def)) => Type::Named {
                        def,
                        arguments: Arr::from_vec(vec![element]),
                    },
                    _ => Type::Array {
                        kind: *kind,
                        element,
                    },
                }
            }
            TypeKind::Bound { .. } => {
                return self.unsupported_type("an associated type", written.span);
            }
            TypeKind::Function { .. } => {
                return self.unsupported_type("a function type", written.span);
            }
            TypeKind::Weak(_) => return self.unsupported_type("`weak`", written.span),
            TypeKind::Optional(inner) => {
                let inner = self.lower_type(inner, this);
                return self.optional(inner, written.span);
            }
            // no lifetime reaches the THIR: what is written is checked here and by `lifetimes`
            TypeKind::View { inner, lifetimes } => {
                self.view_marker(inner, lifetimes.len(), this, written.span);
                return self.lower_head(inner, this);
            }
            // unsized, so only the pointee of a reference
            TypeKind::Dyn(_) => {
                self.report(TypeFaultKind::UnsizedValue, written.span);
                return TypeId::ERROR;
            }
            TypeKind::Opaque(_) => return self.unsupported_type("`impl` as a type", written.span),
            TypeKind::NamedTuple(_) => return self.unsupported_type("a named tuple", written.span),
            TypeKind::Infer => return self.unsupported_type("`_` in a signature", written.span),
            TypeKind::Error => Type::Error,
        };
        self.thir.intern(lowered)
    }

    /// The type of a name, as after `::` in a method block: there a view has no `&`, or one with the
    /// lifetimes the block names.
    pub(crate) fn lower_head(&mut self, written: &hir::Type, this: Option<TypeId>) -> TypeId {
        match &written.kind {
            TypeKind::Path(path) => self.path_type(path, this),
            TypeKind::View { inner, .. } => self.lower_head(inner, this),
            _ => self.lower_type(written, this),
        }
    }

    /// Reports the `&` of a type that is no view, or that names the wrong number of lifetimes.
    fn view_marker(&mut self, inner: &hir::Type, named: usize, this: Option<TypeId>, span: Span) {
        let TypeKind::Path(path) = &inner.kind else {
            self.report(TypeFaultKind::NotAView, span);
            return;
        };
        let lifetimes = match (path.resolution, this) {
            (Resolution::Error, _) => return,
            (Resolution::ThisType, Some(this)) => match self.thir.types().get(this) {
                Type::Named { def, .. } => self.view_lifetimes(*def),
                _ => None,
            },
            _ => self.lifetimes_of_path(path),
        };
        match lifetimes {
            None => self.report(TypeFaultKind::NotAView, span),
            Some(expected) if named != 0 && named != expected => {
                let kind = TypeFaultKind::LifetimeCount {
                    expected,
                    found: named,
                };
                self.report(kind, span);
            }
            Some(_) => (),
        }
    }

    /// The type parameter that stands for `N`, when the length of a `[N]T` is just a `const N uint`.
    fn length_parameter(&mut self, length: hir::BodyId, this: Option<TypeId>) -> Option<TypeId> {
        let source = self.body_of(length)?;
        let hir::ExpressionKind::Path(path) = &source.expression(source.value()).kind else {
            return None;
        };
        if !matches!(path.resolution, Resolution::Generic { .. }) || !path.tail.is_empty() {
            return None;
        }
        Some(self.path_type(path, this))
    }

    fn path_type(&mut self, path: &Path, this: Option<TypeId>) -> TypeId {
        if path.resolution == Resolution::Error {
            return TypeId::ERROR;
        }
        if !path.tail.is_empty() {
            return match (path.resolution, &*path.tail) {
                (Resolution::ThisType | Resolution::Generic { .. }, [segment])
                    if path.generics.is_empty() && segment.generics.is_empty() =>
                {
                    self.associated_type(path, &segment.name, this)
                }
                _ => self.unsupported_type("an associated type of this", path.span),
            };
        }
        if let Resolution::Definition(def) = path.resolution
            && let Some(expected) = self.parameter_count(def)
        {
            return self.struct_type(def, expected, path, this);
        }
        if !path.generics.is_empty() {
            return self.unsupported_type("a generic type", path.span);
        }
        match (path.resolution, this) {
            (Resolution::Primitive(primitive), _) => self.thir.intern(Type::Primitive(primitive)),
            (Resolution::Definition(def), _) => self.named(def, path.span),
            (Resolution::ThisType, Some(this)) => this,
            (Resolution::Generic { owner, index }, Some(this))
                if self.is_this_parameter(owner, index) =>
            {
                this
            }
            (Resolution::Generic { owner, index }, _) => {
                // what is declared around the item comes first
                let before: usize = self
                    .scope
                    .iter()
                    .take_while(|(def, _)| *def != owner)
                    .map(|(_, names)| names.len())
                    .sum();
                let name = self
                    .scope
                    .iter()
                    .find(|(def, _)| *def == owner)
                    .and_then(|(_, names)| names.get(index as usize));
                let Some(name) = name else {
                    return self.unsupported_type("this type parameter", path.span);
                };
                let name = name.str.clone();
                let index = index + before as u32;
                self.thir.intern(Type::Parameter { index, name })
            }
            _ => self.unsupported_type("this type", path.span),
        }
    }

    /// How many type arguments `def` takes; `None` when it is no struct, enum or generic `distinct` type.
    pub(crate) fn parameter_count(&self, def: DefId) -> Option<usize> {
        match &self.item_of(def)?.kind {
            ItemKind::Struct(declaration) => Some(declaration.generics.parameters.len()),
            ItemKind::Enum(declaration) => Some(declaration.generics.parameters.len()),
            ItemKind::Alias(alias)
                if alias.alias == AliasKind::Distinct && !alias.generics.parameters.is_empty() =>
            {
                Some(alias.generics.parameters.len())
            }
            _ => None,
        }
    }

    /// `Pair<int, u8>` written as a type.
    fn struct_type(
        &mut self,
        def: DefId,
        expected: usize,
        path: &Path,
        this: Option<TypeId>,
    ) -> TypeId {
        if path.generics.len() != expected {
            let found = path.generics.len();
            self.report(
                TypeFaultKind::TypeArgumentCount { expected, found },
                path.span,
            );
            return TypeId::ERROR;
        }
        let arguments: Vec<_> = path
            .generics
            .iter()
            .map(|argument| self.lower_type(argument, this))
            .collect();
        if arguments.contains(&TypeId::ERROR) {
            return TypeId::ERROR;
        }
        self.thir.intern(Type::Named {
            def,
            arguments: Arr::from_vec(arguments),
        })
    }

    /// Whether `bound` is `?Sized`, the one maybe-bound.
    pub(crate) fn is_maybe_sized(&self, bound: &hir::Type) -> bool {
        matches!(&bound.kind, TypeKind::Optional(inner) if self.is_sized(inner))
    }

    /// Whether `bound` is `Sized`.
    pub(crate) fn is_sized(&self, bound: &hir::Type) -> bool {
        let TypeKind::Path(path) = &bound.kind else {
            return false;
        };
        let Resolution::Definition(def) = path.resolution else {
            return false;
        };
        self.language.sized == Some(def)
    }

    /// The type a definition names.
    pub(crate) fn named(&mut self, def: DefId, span: Span) -> TypeId {
        let Some(item) = self.item_of(def) else {
            return self.unsupported_type("this type", span);
        };
        match &item.kind {
            ItemKind::Struct(_) | ItemKind::Enum(_) => self.thir.intern(Type::named(def)),
            // nominal: naming it does not ask what it holds, which may be itself; its faults are reported where
            // it is declared
            ItemKind::Alias(alias) if alias.alias == AliasKind::Distinct => {
                self.thir.intern(Type::named(def))
            }
            ItemKind::Alias(_) => self.alias_target(def, span),
            ItemKind::Error => TypeId::ERROR,
            ItemKind::Trait(_) => self.unsupported_type("a trait as a type", span),
            ItemKind::Function(_) | ItemKind::Implementation(_) | ItemKind::Global(_) => {
                self.unsupported_type("this type", span)
            }
        }
    }

    /// What the alias `def` names, worked out once, so that its faults are reported once. `asked_at` is where
    /// the alias is used.
    pub(crate) fn alias_target(&mut self, def: DefId, asked_at: Span) -> TypeId {
        match self.aliases.get(&def) {
            Some(AliasState::Done(target)) => return *target,
            Some(AliasState::Resolving) => {
                let name = self.name_of(def);
                self.report(TypeFaultKind::TypeCycle { name }, asked_at);
                return TypeId::ERROR;
            }
            None => (),
        }
        // what a C type holds is the target's to say, not the declaration's
        if let Some(c_type) = self.language.c_types.get(&def) {
            let primitive = c_type.primitive(self.target);
            return self.thir.intern(Type::Primitive(primitive));
        }
        let Some(item) = self.item_of(def) else {
            return TypeId::ERROR;
        };
        let ItemKind::Alias(alias) = &item.kind else {
            return TypeId::ERROR;
        };

        // only a plain alias can be a cycle: see `named` for a `distinct` type
        if alias.alias == AliasKind::Alias {
            self.aliases.insert(def, AliasState::Resolving);
        }
        let reported = self.faults.len();
        let generic = !alias.generics.parameters.is_empty();
        let mut target = if generic && alias.alias == AliasKind::Alias {
            self.unsupported_type("a generic type", item.span)
        } else if alias.view == ViewKind::View {
            self.unsupported_type("a view type", item.span)
        } else if let Some(limit) = alias.limit {
            let base = self.lower_type(&alias.r#type, None);
            self.limited(base, limit, item.span)
        } else if generic
            && self
                .type_parameters(&alias.generics, TypeDefaults::Refused, item.span)
                .is_none()
        {
            TypeId::ERROR
        } else {
            let scope = vec![(def, names_of(&alias.generics))];
            self.with_parameters(scope, |checker| checker.lower_type(&alias.r#type, None))
        };
        // what cannot be typed of another crate's alias is said where this crate names it
        if def.krate() != self.thir.krate() && self.faults.len() > reported {
            self.faults.truncate(reported);
            target = self.unsupported_type("a type of another crate like this one", asked_at);
        }
        self.aliases.insert(def, AliasState::Done(target));
        target
    }
}
