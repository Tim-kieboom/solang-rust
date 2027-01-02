//! The conversions that are not written: a reference becomes a reference to a trait object where the
//! expected type names it (GRAMMAR 5.18), a reference to an array a slice, and a reference to a built-in
//! pointer one to what it points at, and a `&mut` to an owner the view of it (5.15).

use crate::TypeFaultKind;
use ast::{ArrayKind, Mutable};
use thir::{ExpressionKind, Type, TypeId};
use utils::{collections::array::Arr, span::Span};

use super::{Asker, BodyChecker};
use crate::infer::{Shape, Variable};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The node `value`, of the type `variable`, where `expected` is wanted: itself, or made an object of.
    /// A fault is reported when it can be neither.
    pub(super) fn coerce_value(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
        expected: Variable,
        asker: Asker,
        span: Span,
    ) -> thir::ExpressionId {
        if let Some(object) = self.object(value, variable, expected, span) {
            return object;
        }
        if let Some(slice) = self.array_as_slice(value, variable, expected, span) {
            return slice;
        }
        if let Some(reference) = self.reborrowed(value, variable, expected, asker, span) {
            return reference;
        }
        let span = self.blamed(value, span);
        let faults = self.checker.faults.len();
        self.coerce(variable, expected, asker, span);
        if self.checker.faults.len() > faults {
            self.offer_borrow(value, span);
        }
        value
    }

    /// `&&T` and `&*T` where `&T` is wanted: a reference to what `value` leads to. Not where `T` is still
    /// to be inferred.
    fn reborrowed(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
        expected: Variable,
        asker: Asker,
        span: Span,
    ) -> Option<thir::ExpressionId> {
        let types = self.checker.thir.types();
        let (wanted, target) = self.inference.reference(expected, types)?;
        let (found, referred) = self.inference.reference(variable, types)?;
        let (target_layers, target) = self.layers(target);
        let (found_layers, behind) = self.layers(referred);
        if self.inference.is_open(target) {
            return None;
        }
        let extra = found_layers.len().checked_sub(target_layers.len())?;
        // a `&mut` to an owner coerces to the view of it, and nothing else does without a layer to take off
        if extra == 0 && (wanted.is_mut() || !found.is_mut() || !self.is_fixed_owner(behind, span))
        {
            return None;
        }
        let through = std::iter::once((Some(found), referred)).chain(found_layers);
        let through: Vec<_> = through.take(extra + 1).collect();
        // a `*T` is as mutable as what it is reached through
        if wanted.is_mut() && through.iter().any(|(it, _)| *it == Some(Mutable::Immut)) {
            return None;
        }

        // a shared reference that is there already is copied, anything else is borrowed from
        let copied = !wanted.is_mut() && through[extra].0 == Some(wanted);
        let at = self.body.expression(value).span;
        let mut place = value;
        let mut place_type = variable;
        let derefs = if copied { extra } else { extra + 1 };
        for index in 0..derefs {
            place_type = through.get(index).map(|it| it.1)?;
            place = self
                .node(ExpressionKind::Dereference(place), at, place_type)
                .0;
        }
        let (reference, r#type) = if copied {
            (place, place_type)
        } else {
            let borrowed = self
                .inference
                .structure(Shape::Reference(wanted), vec![place_type]);
            let kind = ExpressionKind::Reference {
                mutable: wanted,
                operand: place,
            };
            (self.node(kind, at, borrowed).0, borrowed)
        };
        self.coerce(r#type, expected, asker, span);
        Some(reference)
    }

    /// Whether `variable` is a `distinct` type over a `[]T`, as `str` is: a `&` to it is the view of what
    /// it owns, and a `&mut` refers to the owner itself (O188).
    fn is_fixed_owner(&mut self, variable: Variable, span: Span) -> bool {
        let Some(owner) = self.inference.known_type(variable) else {
            return false;
        };
        let Some(base) = self.checker.base_of(owner, span) else {
            return false;
        };
        matches!(
            self.checker.thir.types().get(base),
            Type::Array {
                kind: ArrayKind::NoLen,
                ..
            }
        )
    }

    /// The references and `*T`s of `variable` from the outside, each with what it leads to (`None` is a `*T`),
    /// and what is behind them all.
    fn layers(&mut self, mut variable: Variable) -> (Vec<(Option<Mutable>, Variable)>, Variable) {
        let mut layers = Vec::new();
        loop {
            let types = self.checker.thir.types();
            let layer = match self.inference.reference(variable, types) {
                Some((mutable, inner)) => (Some(mutable), inner),
                None => match self.inference.pointee(variable, types) {
                    Some(inner) => (None, inner),
                    None => return (layers, variable),
                },
            };
            layers.push(layer);
            variable = layer.1;
        }
    }

    /// `value` as an object, when an object is expected and it is a reference to something else.
    fn object(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
        expected: Variable,
        span: Span,
    ) -> Option<thir::ExpressionId> {
        let (mutable, wanted) = self
            .inference
            .reference(expected, self.checker.thir.types())?;
        let to = self.inference.known_type(wanted)?;
        let Type::Dyn {
            r#trait,
            associated,
        } = self.checker.thir.types().get(to)
        else {
            return None;
        };
        let (r#trait, associated) = (*r#trait, associated.clone());
        let (found, from) = self
            .inference
            .reference(variable, self.checker.thir.types())?;
        if found != mutable {
            return None;
        }
        let from = self.inference.decide(from, &mut self.checker.thir);
        if from == to || from == TypeId::ERROR {
            return None;
        }
        if !self.checker.unsizes(from, r#trait, &associated) {
            let name = self.checker.name_of(r#trait);
            let r#type = self.type_name(from).into();
            self.fault(TypeFaultKind::BoundNotMet { name, r#type }, span);
            return Some(value);
        }
        let methods = Arr::from_vec(self.checker.object_methods(r#trait));
        let span = self.body.expression(value).span;
        let kind = ExpressionKind::Unsize {
            operand: value,
            methods,
        };
        let r#type = self
            .checker
            .thir
            .intern(Type::Reference { mutable, inner: to });
        Some(self.typed(kind, span, r#type).0)
    }
}
