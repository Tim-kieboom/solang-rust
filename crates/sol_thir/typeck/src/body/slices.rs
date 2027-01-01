//! `[&]T` and `[&mut]T`, which are `&[..]T` and `&mut [..]T`: how a borrowed `[dyn]T` becomes one
//! (GRAMMAR 5.15), and the calls of `std` that index one and loop over it.

use ast::{ArrayKind, CrateId, Mutable};
use collect::DefId;
use thir::{Argument, ExpressionKind, Type};
use utils::collections::array::Arr;
use utils::span::Span;

use super::{BodyChecker, Typed, facts::Asker};
use crate::infer::{Shape, Variable, View};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(CrateId) -> Option<&'a hir::Hir>,
{
    /// Whether `variable` is `[..]T` itself, which has no size.
    pub(super) fn is_unsized_array(&mut self, variable: Variable) -> bool {
        match self.inference.view(variable) {
            View::Known(r#type) => matches!(
                self.checker.thir.types().get(r#type),
                Type::Array {
                    kind: ArrayKind::Unsized,
                    ..
                }
            ),
            View::Holds(shape, _) => matches!(shape, Shape::Array(ArrayKind::Unsized)),
            _ => false,
        }
    }

    /// Whether `variable` is a slice, and whether it may be written through.
    pub(super) fn slice_mutability(&mut self, variable: Variable) -> Option<Mutable> {
        let types = self.checker.thir.types();
        let (mutable, inner) = self.inference.reference(variable, types)?;
        self.is_unsized_array(inner).then_some(mutable)
    }

    /// The variable that the node `value` was typed with.
    fn variable_of(&self, value: thir::ExpressionId) -> Option<Variable> {
        let mut typed = self.expression_types.iter().rev();
        typed.find(|(it, _)| *it == value).map(|&(_, it)| it)
    }

    /// The slice that `value` is or refers to, with the references around it taken off.
    pub(super) fn as_slice(
        &mut self,
        mut value: thir::ExpressionId,
        mut variable: Variable,
    ) -> Option<(Typed, Mutable)> {
        loop {
            // a written `*s` of a slice is what `s` refers to
            if self.is_unsized_array(variable)
                && let ExpressionKind::Dereference(operand) = self.body.expression(value).kind
                && let Some(reference) = self.variable_of(operand)
                && self.slice_mutability(reference).is_some()
            {
                (value, variable) = (operand, reference);
                continue;
            }
            if let Some(mutable) = self.slice_mutability(variable) {
                return Some(((value, variable), mutable));
            }
            let types = self.checker.thir.types();
            let (_, inner) = self.inference.reference(variable, types)?;
            let span = self.body.expression(value).span;
            value = self.node(ExpressionKind::Dereference(value), span, inner).0;
            variable = inner;
        }
    }

    /// The slice whose length `value.len()` reads: `value` is a slice, a reference to one, or `[..]T`
    /// itself, as `a[x..y]` is.
    pub(super) fn slice_to_measure(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
    ) -> Option<thir::ExpressionId> {
        if self.is_unsized_array(variable) {
            let span = self.body.expression(value).span;
            let reference = self
                .inference
                .structure(Shape::Reference(Mutable::Immut), vec![variable]);
            let kind = ExpressionKind::Reference {
                mutable: Mutable::Immut,
                operand: value,
            };
            return Some(self.node(kind, span, reference).0);
        }
        if let Some((array, element)) = self.as_fixed_array(value, variable) {
            let span = self.body.expression(value).span;
            return Some(self.slice_of_fixed(array, element, Mutable::Immut, span).0);
        }
        self.as_slice(value, variable).map(|((slice, _), _)| slice)
    }

    /// The array behind `value` as a slice: `value` is a `[dyn]T` or a reference to one.
    pub(super) fn slice_of_array(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
        mutable: Mutable,
        span: Span,
    ) -> Option<Typed> {
        let (receiver, base) = self.dereferenced(value, variable);
        let name = if mutable.is_mut() {
            "asSliceMut"
        } else {
            "asSlice"
        };
        let method = self.array_method(base, name)?;
        Some(self.call_method(method, (receiver, base), &[], (&[], Some(&[])), span))
    }

    /// `value`, a reference to a `[dyn]T` or a `[N]T`, where `expected` is a slice of the same mutability.
    pub(super) fn array_as_slice(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
        expected: Variable,
        span: Span,
    ) -> Option<thir::ExpressionId> {
        let wanted = self.slice_mutability(expected)?;
        let types = self.checker.thir.types();
        let (found, mut referred) = self.inference.reference(variable, types)?;
        if found != wanted {
            return None;
        }
        // any depth of references composes with it
        while let Some((_, inner)) = self
            .inference
            .reference(referred, self.checker.thir.types())
        {
            referred = inner;
        }
        if self.fixed_items(referred).is_some() {
            let (array, element) = self.as_fixed_array(value, variable)?;
            let (slice, found) = self.slice_of_fixed(array, element, wanted, span);
            self.coerce(found, expected, Asker::Nothing, span);
            return Some(slice);
        }
        let (def, _) = self.inference.named(referred, self.checker.thir.types())?;
        if self.checker.language.dyn_array != Some(def) {
            return None;
        }
        let (slice, found) = self.slice_of_array(value, variable, wanted, span)?;
        self.coerce(found, expected, Asker::Nothing, span);
        Some(slice)
    }

    /// A call of `function`, a free function of `std` that the compiler makes, with `values`.
    pub(super) fn standard_call(&mut self, function: DefId, values: &[Typed], span: Span) -> Typed {
        let Some(signature) = self.signature(function, span) else {
            return self.error_node(span);
        };
        let parameters = self.type_variables(signature.generics.len());
        let mut arguments = Vec::with_capacity(values.len());
        for (index, (&(value, variable), declared)) in
            values.iter().zip(&signature.parameters).enumerate()
        {
            let expected = self.instantiate(declared.r#type, &parameters);
            let at = self.body.expression(value).span;
            self.coerce(variable, expected, Asker::Nothing, at);
            let name = declared.name.clone();
            arguments.push(Argument { index, name, value });
        }
        let result = self.instantiate(signature.return_type, &parameters);
        let kind = ExpressionKind::Call {
            function,
            generics: Default::default(),
            receiver: None,
            arguments: Arr::from_vec(arguments),
        };
        let typed = self.node(kind, span, result);
        let bounds = signature.bounds.to_vec();
        self.generic_call(typed.0, function, parameters, bounds, Vec::new());
        typed
    }

    /// `slice`, a `&mut [..]T` or a `&[..]T`, as a `&[..]T`.
    pub(super) fn shared_slice(&mut self, slice: Typed, mutable: Mutable) -> Typed {
        if !mutable.is_mut() {
            return slice;
        }
        let (value, variable) = slice;
        let types = self.checker.thir.types();
        let Some((_, inner)) = self.inference.reference(variable, types) else {
            return slice;
        };
        let shared = self
            .inference
            .structure(Shape::Reference(Mutable::Immut), vec![inner]);
        let span = self.body.expression(value).span;
        // `&*slice`, a shared reborrow: two of them live at once, where the `&mut` itself is one borrow
        let referred = self.node(ExpressionKind::Dereference(value), span, inner).0;
        let kind = ExpressionKind::Reference {
            mutable: Mutable::Immut,
            operand: referred,
        };
        self.node(kind, span, shared)
    }
}
