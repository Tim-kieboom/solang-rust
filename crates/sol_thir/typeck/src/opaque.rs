//! `impl Bound` as the return type of a function (GRAMMAR 3): the function's body decides the type, which is the
//! same for all it returns, and a caller has only what the bounds give.

use ast::CrateId;
use collect::DefId;
use thir::{Type, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    span::Span,
};

use crate::{Checker, TypeFaultKind, traits::Container};

impl<'a, F> Checker<'a, F>
where
    F: Fn(CrateId) -> Option<&'a hir::Hir>,
{
    /// The type that stands for what `function`, with `count` type parameters, returns, and what it asks of it.
    pub(crate) fn opaque_return(
        &mut self,
        function: DefId,
        written: &[hir::Type],
        receiver: Option<TypeId>,
        count: usize,
        span: Span,
    ) -> TypeId {
        let mut paths = Vec::with_capacity(written.len());
        let mut bindings = Vec::new();
        for bound in written {
            match &bound.kind {
                hir::TypeKind::Bound {
                    path,
                    bindings: own,
                } => {
                    let path = hir::Type::new(hir::TypeKind::Path(path.clone()), bound.span);
                    if let Some((r#trait, _)) = self.trait_of(&path) {
                        bindings.extend(own.iter().map(|binding| (r#trait, binding.clone())));
                    }
                    paths.push(path);
                }
                _ => paths.push(bound.clone()),
            }
        }
        if paths
            .iter()
            .any(|bound| !self.is_maybe_sized(bound) && !self.is_bound(bound))
        {
            return self.unsupported_type("this `impl` bound", span);
        }

        let mut associated = Vec::with_capacity(bindings.len());
        for (r#trait, binding) in bindings {
            let name = binding.name.as_str();
            let Some(def) = self.associated_of(r#trait, name) else {
                let (name, on) = (name.into(), self.name_of(r#trait));
                self.report(TypeFaultKind::UnknownItem { name, on }, span);
                return TypeId::ERROR;
            };
            associated.push((def, self.lower_type(&binding.r#type, receiver)));
        }
        associated.sort_by_key(|(def, _)| *def);

        let mut asked = self.bounds_of(&paths);
        asked.callable = self.callable_of(&paths, receiver);
        self.opaques.insert(function, asked);
        let arguments = (0..count)
            .map(|index| {
                self.thir.intern(Type::Parameter {
                    index: index as u32,
                    name: SharedStr::new("impl"),
                })
            })
            .collect::<Vec<_>>();
        self.thir.intern(Type::Opaque {
            function,
            arguments: Arr::from_vec(arguments),
            associated: Arr::from_vec(associated),
        })
    }

    /// Whether `function` is a method of an impl of a trait.
    pub(crate) fn implements_trait(&self, function: DefId) -> bool {
        matches!(
            self.container(function),
            Some(Container::Implementation(_, implementation)) if !implementation.traits.is_empty()
        )
    }

    /// Whether `r#type` is the `impl` result of a method of a trait, which no body decides.
    pub(crate) fn is_left_to_impls(&self, r#type: TypeId) -> bool {
        matches!(
            self.thir.types().get(r#type),
            Type::Opaque { function, .. }
                if matches!(self.container(*function), Some(Container::Trait(_)))
        )
    }

    /// Whether `found` has what the `impl` result `declared` of a method of a trait promises.
    pub(crate) fn fills(&mut self, declared: TypeId, found: TypeId) -> bool {
        let Type::Opaque {
            function,
            associated,
            ..
        } = self.thir.types().get(declared)
        else {
            return false;
        };
        let (function, associated) = (*function, associated.clone());
        let Some(asked) = self.opaques.get(&function).cloned() else {
            return false;
        };
        asked
            .traits
            .iter()
            .all(|&r#trait| self.satisfies(found, r#trait))
            && associated.iter().all(|&(associated, wanted)| {
                let given = self.thir.intern(Type::Associated {
                    base: found,
                    associated,
                });
                self.normalize(given) == wanted
            })
    }

    /// The associated type `name` of `r#trait` or of a supertrait of it.
    fn associated_of(&self, r#trait: DefId, name: &str) -> Option<DefId> {
        self.with_supertraits(&[r#trait])
            .into_iter()
            .filter_map(|r#trait| match &self.item_of(r#trait)?.kind {
                hir::ItemKind::Trait(declaration) => Some(declaration),
                _ => None,
            })
            .flat_map(|declaration| declaration.associated_types.iter())
            .find(|associated| associated.name.as_str() == name)
            .map(|associated| associated.def)
    }

    /// Keeps `hidden` as what `function` returns, when it has what the signature promises.
    pub(crate) fn hide(&mut self, function: DefId, declared: TypeId, hidden: TypeId, span: Span) {
        let Type::Opaque { associated, .. } = self.thir.types().get(declared) else {
            return;
        };
        let associated = associated.clone();
        if hidden == TypeId::ERROR {
            return;
        }
        if matches!(self.thir.types().get(hidden), Type::Opaque { function: of, .. } if *of == function)
        {
            self.unsupported_type("an `impl` that only the function itself decides", span);
            return;
        }
        let Some(asked) = self.opaques.get(&function).cloned() else {
            return;
        };
        for &r#trait in asked.traits.iter() {
            if !self.satisfies(hidden, r#trait) {
                let name = self.name_of(r#trait);
                let r#type = self.type_name(hidden).into();
                self.report(TypeFaultKind::BoundNotMet { name, r#type }, span);
            }
        }
        for &(associated, wanted) in associated.iter() {
            let found = self.thir.intern(Type::Associated {
                base: hidden,
                associated,
            });
            let found = self.normalize(found);
            if found != wanted && found != TypeId::ERROR {
                let name = self.name_of(associated);
                let r#type = self.type_name(hidden).into();
                self.report(TypeFaultKind::BoundNotMet { name, r#type }, span);
            }
        }
        self.thir.set_hidden(function, hidden);
    }
}
