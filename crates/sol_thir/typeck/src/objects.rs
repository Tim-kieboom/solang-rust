//! Trait objects (GRAMMAR 5.18): what `dyn Trait` is, which methods are in it, what can become one, and what a
//! trait asks of `This` for its methods to be declared.

use ast::ThisType;
use collect::DefId;
use hir::{AssociatedTypeBinding, FunctionKind, ItemKind, TypeKind};
use thir::{Type, TypeId};
use utils::{collections::array::Arr, span::Span};

use crate::{Checker, TypeFaultKind, items::opaque};

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The unsized type `dyn bounds`, which only a pointer may hold.
    pub(crate) fn object_type(
        &mut self,
        bounds: &[hir::Type],
        this: Option<TypeId>,
        span: Span,
    ) -> TypeId {
        let [bound] = bounds else {
            return self.unsupported_type("more than one bound on `dyn`", span);
        };
        let none: &[AssociatedTypeBinding] = &[];
        let (written, bindings) = match &bound.kind {
            TypeKind::Bound { path, bindings } => {
                let written = hir::Type::new(TypeKind::Path(path.clone()), bound.span);
                (written, &**bindings)
            }
            _ => (bound.clone(), none),
        };
        let Some((r#trait, _)) = self.trait_of(&written) else {
            return self.unsupported_type("a `dyn` of this", bound.span);
        };

        // a table has no place for the arguments of a trait yet
        if self.is_generic_trait(r#trait) {
            return self.unsupported_type("a `dyn` of a generic trait", bound.span);
        }

        if self.has_constant(r#trait) {
            let name = self.name_of(r#trait);
            self.report(TypeFaultKind::NotObjectSafe { name }, bound.span);
            return TypeId::ERROR;
        }

        let declared: Vec<_> = self
            .with_supertraits(&[r#trait])
            .into_iter()
            .filter_map(|r#trait| match &self.item_of(r#trait)?.kind {
                ItemKind::Trait(declaration) => Some(declaration),
                _ => None,
            })
            .flat_map(|declaration| declaration.associated_types.iter())
            .map(|associated| (associated.def, associated.name.clone()))
            .collect();
        let mut associated = Vec::with_capacity(declared.len());
        for binding in bindings {
            let found = declared
                .iter()
                .find(|(_, name)| name.as_str() == binding.name.as_str());
            let r#type = self.lower_type(&binding.r#type, this);
            match found {
                Some((def, _)) => associated.push((*def, r#type)),
                None => {
                    let name = binding.name.as_str().into();
                    let on = self.name_of(r#trait);
                    self.report(TypeFaultKind::UnknownItem { name, on }, bound.span);
                    return TypeId::ERROR;
                }
            }
        }
        for (def, name) in &declared {
            if !associated.iter().any(|(it, _)| it == def) {
                let name = name.as_str().into();
                self.report(TypeFaultKind::UnspecifiedAssocType { name }, bound.span);
                return TypeId::ERROR;
            }
        }
        if associated.iter().any(|(_, it)| *it == TypeId::ERROR) {
            return TypeId::ERROR;
        }
        // one type however they are written
        associated.sort_by_key(|(def, _)| *def);
        self.thir.intern(Type::Dyn {
            r#trait,
            associated: Arr::from_vec(associated),
        })
    }

    /// Whether `r#trait` or a supertrait of it has an associated constant, which no object could give
    /// (GRAMMAR 5.18).
    fn has_constant(&self, r#trait: DefId) -> bool {
        self.with_supertraits(&[r#trait])
            .into_iter()
            .filter_map(|r#trait| match &self.item_of(r#trait)?.kind {
                ItemKind::Trait(declaration) => Some(declaration),
                _ => None,
            })
            .flat_map(|declaration| declaration.methods.iter())
            .any(|method| self.is_constant(*method))
    }

    /// Whether a call through a trait object can run `method` of a trait: it takes `this`, has no type
    /// parameters of its own and does not say `where This: Sized`.
    pub(crate) fn in_object(&self, method: DefId) -> bool {
        let Some(ItemKind::Function(function)) = self.item_of(method).map(|it| &it.kind) else {
            return false;
        };
        let takes_this = matches!(
            &function.kind,
            FunctionKind::Method { this, .. } if this.ty != ThisType::NONE
        );
        takes_this
            && function.generics.parameters.is_empty()
            && !function
                .parameters
                .iter()
                .any(|parameter| opaque(&parameter.r#type))
            && !self.requires_sized_this(function)
    }

    fn requires_sized_this(&self, function: &hir::Function) -> bool {
        function
            .this_bounds
            .iter()
            .any(|bound| self.is_sized(bound))
    }

    /// The methods an object of `r#trait` has, those of its supertraits too: what its table holds.
    pub(crate) fn object_methods(&mut self, r#trait: DefId) -> Vec<DefId> {
        let mut methods: Vec<_> = self
            .with_supertraits(&[r#trait])
            .into_iter()
            .filter_map(|r#trait| match &self.item_of(r#trait)?.kind {
                ItemKind::Trait(declaration) => Some(declaration),
                _ => None,
            })
            .flat_map(|declaration| declaration.methods.iter().copied())
            .filter(|method| self.in_object(*method))
            .collect();
        methods.retain(|&method| !self.gives_this(method));
        methods
    }

    /// Whether `method` names `This` beyond its receiver, which leaves it out of an object.
    fn gives_this(&mut self, method: DefId) -> bool {
        self.signature_of(method)
            .is_some_and(|signature| self.names_this(&signature))
    }

    /// Whether `&from` can become `&dyn trait` with the associated types `associated`: `from` is an object of
    /// a subtrait, or a sized type that implements the trait.
    pub(crate) fn unsizes(
        &mut self,
        from: TypeId,
        r#trait: DefId,
        associated: &[(DefId, TypeId)],
    ) -> bool {
        match self.thir.types().get(from) {
            Type::Dyn {
                r#trait: of,
                associated: given,
            } => {
                let fixed = associated.iter().all(|wanted| given.contains(wanted));
                let of = *of;
                fixed && self.with_supertraits(&[of]).contains(&r#trait)
            }
            // the object would need a pointer to carry the length too
            Type::Array {
                kind: ast::ArrayKind::Unsized,
                ..
            } => false,
            Type::Named { def, .. } if Some(*def) == self.language.str => false,
            Type::Parameter { index, .. }
                if self
                    .bounds
                    .get(*index as usize)
                    .is_none_or(|bounds| bounds.size == thir::Size::MaybeUnsized) =>
            {
                false
            }
            _ => {
                if !self.satisfies(from, r#trait) {
                    return false;
                }
                associated.iter().all(|&(associated, wanted)| {
                    let given = self.thir.intern(Type::Associated {
                        base: from,
                        associated,
                    });
                    self.normalize(given) == wanted
                })
            }
        }
    }

    /// Whether the signature of `method` names `This` other than for `this` and its associated types. GRAMMAR
    /// does not say what such a call through an object does.
    pub(crate) fn names_this(&self, signature: &thir::Signature) -> bool {
        let Some(this) = signature.generics.len().checked_sub(1) else {
            return false;
        };
        signature
            .parameters
            .iter()
            .map(|parameter| parameter.r#type)
            .chain([signature.return_type])
            .any(|r#type| self.names_parameter(r#type, this as u32))
    }

    fn names_parameter(&self, r#type: TypeId, this: u32) -> bool {
        let part = |it: &TypeId| self.names_parameter(*it, this);
        match self.thir.types().get(r#type) {
            Type::Parameter { index, .. } => *index == this,
            Type::Named { arguments, .. } => arguments.iter().any(part),
            Type::Reference { inner, .. } => part(inner),
            Type::Pointer(inner) => part(inner),
            Type::Tuple(items) => items.iter().any(part),
            Type::Array { element, .. } => part(element),
            Type::Counted { length, element } => part(length) || part(element),
            Type::Opaque { arguments, .. } => arguments.iter().any(part),
            Type::Associated { .. }
            | Type::Dyn { .. }
            | Type::Primitive(_)
            | Type::Length(_)
            | Type::Limited { .. }
            | Type::Error => false,
        }
    }

    /// Whether a value of `r#type` holds a `This`, the type parameter `this`, in itself.
    fn holds_by_value(&self, r#type: TypeId, this: u32) -> bool {
        let part = |it: &TypeId| self.holds_by_value(*it, this);
        match self.thir.types().get(r#type) {
            Type::Parameter { index, .. } => *index == this,
            Type::Named { arguments, .. } => arguments.iter().any(part),
            Type::Tuple(items) => items.iter().any(part),
            Type::Array {
                kind: ast::ArrayKind::Fixed(_),
                element,
            }
            | Type::Counted { element, .. } => part(element),
            _ => false,
        }
    }

    /// `This` may be unsized in a trait, so a method that takes or gives one by value says it is not.
    pub(crate) fn unsized_by_value(&mut self, method: DefId) {
        let Some(item) = self.item_of(method) else {
            return;
        };
        let ItemKind::Function(function) = &item.kind else {
            return;
        };
        // `const MAX This` is how a trait names a value of its type (GRAMMAR 5.13)
        if matches!(function.kind, FunctionKind::Constant) {
            return;
        }
        if let Some(bound) = function.this_bounds.iter().find(|it| !self.is_sized(it)) {
            self.unsupported_type("a bound on `This` other than `Sized`", bound.span);
            return;
        }
        if self.requires_sized_this(function) {
            return;
        }
        // one that is out of the object anyway has the bound implied (GRAMMAR 5.18, O180)
        if !self.in_object(method) || self.gives_this(method) {
            return;
        }
        let Some(signature) = self.signature_of(method) else {
            return;
        };
        let Some(this) = signature.generics.len().checked_sub(1) else {
            return;
        };
        let by_value = signature
            .this
            .iter()
            .any(|it| self.holds_by_value(it.r#type, this as u32));
        if by_value {
            self.report(TypeFaultKind::UnsizedByValue, item.span);
        }
    }
}
