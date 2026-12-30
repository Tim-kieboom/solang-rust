//! `collect`, `join` and `sum` (PRELUDE 4): what takes every item of an iterator or an array at once. `collect`
//! is the generator `[for it]`, and the other two call the function of `std` that fits the type of the items.

use ast::{CrateId, Mutable};
use thir::{Type, TypeId};
use utils::span::Span;
use vocab::{Ident, Literal};

use super::{BodyChecker, Typed};
use crate::{
    fault::TypeFaultKind,
    infer::{Variable, is_float, is_integer},
};

/// Which of the two, with what it was given.
enum Consumer {
    Join(hir::ExpressionId),
    Sum,
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(CrateId) -> Option<&'a hir::Hir>,
{
    /// The call, when `name` is one of the three on an iterator or an array that has no method of that name.
    pub(super) fn consumer(
        &mut self,
        (receiver, variable): Typed,
        source: hir::ExpressionId,
        name: &Ident,
        arguments: &[hir::Argument],
        span: Span,
    ) -> Option<Typed> {
        let consumer = match (name.as_str(), arguments) {
            ("collect", []) => None,
            ("join", [separator]) => Some(Consumer::Join(separator.value)),
            ("sum", []) => Some(Consumer::Sum),
            _ => return None,
        };
        // a range that nothing has said the integer of counts `int`s
        let decided = self.inference.decide(variable, &mut self.checker.thir);
        let base = self.pointed_at(decided);
        if base == TypeId::ERROR || self.has_method(base, name.as_str(), span) {
            return None;
        }
        let iterator = self.checker.language.iterator?;
        let is_iterator = self.checker.satisfies(base, iterator);
        let Some(consumer) = consumer else {
            return is_iterator.then(|| self.deferred(source, None, (receiver, variable), span));
        };
        let items = match is_iterator {
            true => (receiver, variable),
            // an array gives its items by reference, as `iter()` does
            false => {
                let slice = self.slice_of_any(receiver, variable, span)?;
                self.slice_iterator(slice, Mutable::Immut, span)
            }
        };
        Some(self.consume(consumer, items, span))
    }

    /// `value`, an array or a slice or a reference to one, as a `&[..]T`.
    fn slice_of_any(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
        span: Span,
    ) -> Option<Typed> {
        if let Some((array, element)) = self.as_fixed_array(value, variable) {
            return Some(self.slice_of_fixed(array, element, Mutable::Immut, span));
        }
        if let Some((slice, mutable)) = self.as_slice(value, variable) {
            return Some(self.shared_slice(slice, mutable));
        }
        self.slice_of_array(value, variable, Mutable::Immut, span)
    }

    /// Gathers what `iterator` gives and calls the function of `std` for items of that type.
    fn consume(&mut self, consumer: Consumer, iterator: Typed, span: Span) -> Typed {
        let Some(gather) = self.checker.language.gather else {
            return self.not_yet("this call", span);
        };
        // the type of the items is found by that of the iterator, which has to be known for that
        if self.inference.decide(iterator.1, &mut self.checker.thir) == TypeId::ERROR {
            return self.error_node(span);
        }
        let gathered = self.standard_call(gather, &[iterator], span);
        // what the items are is an associated type until the variable that holds it is decided
        let element = self
            .inference
            .named(gathered.1, self.checker.thir.types())
            .and_then(|(_, arguments)| arguments.first().copied());
        let Some(element) = element else {
            return self.error_node(span);
        };
        let element = self.inference.finish(element, &mut self.checker.thir);
        let language = &self.checker.language;
        let (function, values) = match consumer {
            Consumer::Sum => {
                let (function, number) = match self.checker.thir.types().get(element) {
                    Type::Reference { inner, .. } => (language.sum_refs, *inner),
                    _ => (language.sum_values, element),
                };
                // what an empty one adds up to
                let zero = match self.checker.thir.types().get(number) {
                    Type::Primitive(primitive) if is_integer(*primitive) => Literal::Int(0),
                    Type::Primitive(primitive) if is_float(*primitive) => Literal::Float(0.0),
                    _ => {
                        let r#type = self.type_name(number).into();
                        let name = "Summand".into();
                        self.fault(TypeFaultKind::BoundNotMet { name, r#type }, span);
                        return self.error_node(span);
                    }
                };
                let zero = self.literal(&zero, span);
                (function, vec![gathered, zero])
            }
            Consumer::Join(separator) => {
                let str = language.str;
                let function = match self.references_around(element) {
                    0 => language.join_texts,
                    1 => language.join_refs,
                    2 => language.join_ref_refs,
                    _ => None,
                };
                let text = self.pointed_at(element);
                let is_text = matches!(
                    self.checker.thir.types().get(text),
                    Type::Named { def, .. } if Some(*def) == str
                );
                if !is_text && text != TypeId::ERROR {
                    let found = self.type_name(element).into();
                    let expected = "a text".into();
                    self.fault(TypeFaultKind::MismatchedTypes { expected, found }, span);
                    return self.error_node(span);
                }
                let separator = self.expression(separator);
                (function, vec![gathered, separator])
            }
        };
        match function {
            Some(function) => self.standard_call(function, &values, span),
            None => self.not_yet("this call", span),
        }
    }

    /// What `r#type` is behind its references.
    fn pointed_at(&self, r#type: TypeId) -> TypeId {
        match self.checker.thir.types().get(r#type) {
            Type::Reference { inner, .. } => self.pointed_at(*inner),
            _ => r#type,
        }
    }

    fn references_around(&self, r#type: TypeId) -> usize {
        match self.checker.thir.types().get(r#type) {
            Type::Reference { inner, .. } => 1 + self.references_around(*inner),
            _ => 0,
        }
    }
}
