//! `AutoClone` (GRAMMAR 5.14): the types that are copied where others are moved. A type of the program says so
//! with an impl, and every part of it has to be one too.

use ast::Mutable;
use hir::ItemKind;
use thir::{Type, TypeId};
use utils::span::Span;

use crate::{Checker, TypeFaultKind};

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// Whether `r#type` is `AutoClone` without an impl: a primitive, a shared reference, a type of C, and a
    /// tuple, `?T` or `Res` whose parts are.
    pub(crate) fn copies_by_itself(&mut self, r#type: TypeId) -> bool {
        match self.thir.types().get(r#type) {
            Type::Primitive(_) | Type::Limited { .. } => true,
            Type::Reference { mutable, .. } => *mutable == Mutable::Immut,
            Type::Tuple(parts) => {
                let parts: Vec<_> = parts.iter().copied().collect();
                self.all_copy(&parts)
            }
            Type::Named { def, .. } if self.language.c_types.contains_key(def) => true,
            Type::Named { def, .. }
                if let Some(thir::Item::Closure(closure)) = self.thir.item(*def) =>
            {
                let fields: Vec<_> = closure
                    .structure
                    .fields
                    .iter()
                    .map(|it| it.r#type)
                    .collect();
                self.all_copy(&fields)
            }
            Type::Named { def, arguments }
                if Some(*def) == self.language.option || Some(*def) == self.language.result =>
            {
                let parts: Vec<_> = arguments.iter().copied().collect();
                self.all_copy(&parts)
            }
            _ => false,
        }
    }

    /// Reports an impl of `AutoClone` for a type that holds what is moved.
    pub(crate) fn parts_copy(
        &mut self,
        implementation: &hir::Implementation,
        receiver: TypeId,
        span: Span,
    ) {
        let bounds = self.parameter_bounds(&implementation.generics).into();
        let outer = std::mem::replace(&mut self.bounds, bounds);
        let parts = self.parts(receiver);
        if let Some(part) = self.not_copy(&parts) {
            let r#type = self.type_name(receiver).into();
            let part = self.type_name(part).into();
            self.report(TypeFaultKind::CannotDerive { r#type, part }, span);
        }
        self.bounds = outer;
    }

    /// The first of `parts` that is moved.
    fn not_copy(&mut self, parts: &[TypeId]) -> Option<TypeId> {
        let auto_clone = self.language.auto_clone?;
        parts
            .iter()
            .copied()
            .find(|&part| !self.satisfies(part, auto_clone))
    }

    fn all_copy(&mut self, parts: &[TypeId]) -> bool {
        // a language item that is missing is reported where `std` is read
        let Some(auto_clone) = self.language.auto_clone else {
            return true;
        };
        parts.iter().all(|&part| self.satisfies(part, auto_clone))
    }

    /// The types of what a value of `r#type` holds: the fields of a struct, those of every variant of an
    /// enum, and what a `distinct` type is made of.
    pub(crate) fn parts(&mut self, r#type: TypeId) -> Vec<TypeId> {
        let Type::Named { def, arguments } = self.thir.types().get(r#type) else {
            return Vec::new();
        };
        let (def, arguments) = (*def, arguments.iter().copied().collect::<Vec<_>>());
        // a closure is no item that is written
        if let Some(thir::Item::Closure(closure)) = self.thir.item(def) {
            let fields: Vec<_> = closure
                .structure
                .fields
                .iter()
                .map(|it| it.r#type)
                .collect();
            return fields
                .into_iter()
                .map(|field| self.substitute(field, &arguments))
                .collect();
        }
        let Some((kind, span)) = self.item_of(def).map(|item| (&item.kind, item.span)) else {
            return Vec::new();
        };
        let declared: Vec<TypeId> = match kind {
            ItemKind::Struct(_) => self.structure_of(def).map_or_else(Vec::new, |it| {
                it.fields.iter().map(|field| field.r#type).collect()
            }),
            ItemKind::Enum(_) => self.enum_of(def).map_or_else(Vec::new, |it| {
                it.variants
                    .iter()
                    .flat_map(|variant| variant.fields.iter().map(|field| field.r#type))
                    .collect()
            }),
            ItemKind::Alias(_) => vec![self.alias_target(def, span)],
            _ => Vec::new(),
        };
        declared
            .into_iter()
            .map(|part| self.substitute(part, &arguments))
            .collect()
    }
}
