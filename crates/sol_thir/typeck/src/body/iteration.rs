//! Ranges, and the two calls that lowering makes of a `for` loop over items: `IntoIterator.intoIter(x)`
//! and `Iterator.next(&mut iterator)` (GRAMMAR 5.5, 5.9).
//!
//! `IntoIterator` has a type argument and returns an `impl Iterator`, which typeck does not have yet, so only
//! what is an `Iterator` itself is looped over, and `intoIter` gives it back.

use ast::{ArrayKind, CrateId, RangeKind};
use thir::{Argument, ExpressionKind, Type, TypeId};
use utils::collections::array::Arr;
use utils::span::Span;
use vocab::Literal;

use super::{BodyChecker, Typed, facts::Asker};
use crate::fault::TypeFaultKind;

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(CrateId) -> Option<&'a hir::Hir>,
{
    /// `start..end` and `start..=end`: the struct of `std` that holds both.
    pub(super) fn range(
        &mut self,
        start: Option<hir::ExpressionId>,
        end: Option<hir::ExpressionId>,
        kind: RangeKind,
        span: Span,
    ) -> Typed {
        let (Some(start), Some(end)) = (start, end) else {
            return self.not_yet("a range without both ends", span);
        };
        let language = &self.checker.language;
        let def = match kind {
            RangeKind::Exclusive => language.range,
            RangeKind::Inclusive => language.range_inclusive,
        };
        let Some((def, fields)) = def.and_then(|def| Some((def, self.checker.structure_of(def)?)))
        else {
            return self.not_yet("a range", span);
        };

        let (start, of) = self.expression(start);
        let (end, other) = self.expression(end);
        let at = self.body.expression(end).span;
        self.coerce(other, of, Asker::Nothing, at);
        let parameters = self.type_variables(fields.generics.len());
        if let Some(&element) = parameters.first() {
            self.coerce(of, element, Asker::Nothing, span);
        }
        let own = self.own_type(def, &fields.generics);
        let result = self.instantiate(own, &parameters);

        let mut values = vec![start, end];
        // no end has been given yet
        if kind == RangeKind::Inclusive {
            values.push(self.literal(&Literal::Bool(false), span).0);
        }
        let values = values.into_iter().enumerate();
        let kind = ExpressionKind::Struct {
            r#struct: def,
            fields: Arr::from_vec(
                values
                    .map(|(index, value)| {
                        let name = fields.fields[index].name.clone();
                        Argument { index, name, value }
                    })
                    .collect(),
            ),
            base: None,
        };
        self.node(kind, span, result)
    }

    /// `IntoIterator.intoIter(collection)`: the collection itself, which has to be an iterator.
    pub(super) fn loop_iterator(&mut self, arguments: &[hir::Argument], span: Span) -> Typed {
        let [collection] = arguments else {
            return self.unchecked_call(arguments, span);
        };
        let (value, variable) = self.expression(collection.value);
        let r#type = self.inference.decide(variable, &mut self.checker.thir);
        if r#type == TypeId::ERROR {
            return (value, variable);
        }
        let at = self.body.expression(value).span;
        if self.is_array(r#type) {
            return self.not_yet("a loop over the items of an array", at);
        }
        // `&mut iterator` goes on where the loop stops
        let iterator = match self.checker.thir.types().get(r#type) {
            Type::Reference { mutable, inner } if mutable.is_mut() => *inner,
            _ => r#type,
        };
        let Some(r#trait) = self.checker.language.iterator else {
            return self.not_yet("a loop over items", at);
        };
        if !self.checker.satisfies(iterator, r#trait) {
            let name = self.checker.name_of(r#trait);
            let r#type = self.type_name(r#type).into();
            self.fault(TypeFaultKind::BoundNotMet { name, r#type }, at);
            return self.error_node(at);
        }
        (value, variable)
    }

    /// Whether `r#type` is an array, or a reference to one.
    fn is_array(&self, r#type: TypeId) -> bool {
        match self.checker.thir.types().get(r#type) {
            Type::Reference { inner, .. } => self.is_array(*inner),
            Type::Array { kind, .. } => matches!(kind, ArrayKind::Unsized | ArrayKind::Fixed(_)),
            Type::Named { def, .. } => {
                let language = &self.checker.language;
                [language.dyn_array, language.fixed_array].contains(&Some(*def))
            }
            _ => false,
        }
    }

    /// `Iterator.next(&mut iterator)`: the `next` of the trait, also for a type that has a method of its
    /// own with that name.
    pub(super) fn next_item(&mut self, arguments: &[hir::Argument], span: Span) -> Typed {
        let [iterator] = arguments else {
            return self.unchecked_call(arguments, span);
        };
        let (value, variable) = self.expression(iterator.value);
        let (receiver, base) = self.dereferenced(value, variable);
        let Some(r#trait) = self.checker.language.iterator else {
            return self.error_node(span);
        };
        if base == TypeId::ERROR {
            return self.error_node(span);
        }
        let method = match self.checker.thir.types().get(base) {
            // picked by monomorphization, or from the object's table
            Type::Parameter { .. } | Type::Dyn { .. } => {
                self.checker.trait_members(r#trait, "next").first().copied()
            }
            _ => self.checker.impl_method(base, r#trait, "next"),
        };
        let Some(method) = method else {
            // the impl has no `next`, which is said at the impl
            return self.error_node(span);
        };
        self.call_method(method, (receiver, base), &[], (&[], &[]), span)
    }
}
