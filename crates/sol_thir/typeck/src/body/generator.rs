//! Generators (GRAMMAR 5.7): `[for el in source => body]`, whose items `std` gathers in a `[dyn]T`.
//! A generator takes its type from what it is used as, so its body is typed once the rest is.

use ast::{ArrayKind, CrateId};
use thir::{ExpressionKind, Type, TypeId};
use utils::span::Span;

use super::{BodyChecker, Typed, facts::Asker};
use crate::fault::TypeFaultKind;
use crate::infer::{Class, Variable};

/// A generator that waits for its type.
pub(super) struct Generator {
    source: hir::ExpressionId,
    item: Option<hir::ExpressionId>,
    /// the iterator of the source
    iterator: Typed,
    /// what stands for the array until its type is known
    node: thir::ExpressionId,
    array: Variable,
    span: Span,
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(CrateId) -> Option<&'a hir::Hir>,
{
    pub(super) fn generator(
        &mut self,
        source: hir::ExpressionId,
        item: Option<hir::ExpressionId>,
        span: Span,
    ) -> Typed {
        let argument = hir::Argument {
            name: None,
            value: source,
        };
        let iterator = self.loop_iterator(&[argument], span);
        self.deferred(source, item, iterator, span)
    }

    /// The array of what `iterator` gives, which takes its type from what it is used as.
    pub(super) fn deferred(
        &mut self,
        source: hir::ExpressionId,
        item: Option<hir::ExpressionId>,
        iterator: Typed,
        span: Span,
    ) -> Typed {
        let array = self.inference.unknown(Class::Any);
        // the items are what stands for the array until then
        let typed = self.node(ExpressionKind::Cast(iterator.0), span, array);
        self.generators.push(Generator {
            source,
            item,
            iterator,
            node: typed.0,
            array,
            span,
        });
        typed
    }

    /// `[dyn]T.[for ..]`: the generator, whose type the cast writes.
    pub(super) fn generator_cast(
        &mut self,
        written: &hir::Type,
        generator: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let target = self.written_type(written);
        let typed = self.expression(generator);
        let target = self.inference.known(target);
        self.coerce(typed.1, target, Asker::Nothing, span);
        (typed.0, target)
    }

    pub(super) fn finish_generators(&mut self) {
        // in the order they are written in; one inside another is found while that one is typed
        while !self.generators.is_empty() {
            let generator = self.generators.remove(0);
            self.finish_generator(generator);
        }
    }

    fn finish_generator(&mut self, generator: Generator) {
        let span = generator.span;
        let Some(target) = self.inference.known_type(generator.array) else {
            // an open element is what the body says, the array around it has to be written
            match self
                .inference
                .named(generator.array, self.checker.thir.types())
            {
                Some((def, arguments)) if Some(def) == self.checker.language.dyn_array => {
                    self.gathered(&generator, arguments.first().copied());
                }
                _ => self.fault(TypeFaultKind::UntypedGenerator, span),
            }
            return;
        };
        let (element, fixed) = match self.checker.thir.types().get(target) {
            Type::Named { def, arguments } if Some(*def) == self.checker.language.dyn_array => {
                (arguments.first().copied(), None)
            }
            Type::Array {
                kind: ArrayKind::NoLen,
                element,
            } => (Some(*element), Some(*element)),
            _ => {
                if target != TypeId::ERROR {
                    self.not_yet("a generator of an array of this type", span);
                }
                return;
            }
        };
        let element = element.map(|element| self.inference.known(element));
        let Some(array) = self.gathered(&generator, element) else {
            return;
        };
        let value = match fixed {
            Some(element) => self.fixed_from(target, element, (generator.source, array), span),
            None => array,
        };
        let block = ExpressionKind::Block {
            statements: Default::default(),
            tail: Some(value.0),
        };
        self.body.set_expression_kind(generator.node, block);
    }

    /// The call that gathers the items in a `[dyn]T`, with `element` for what that is to hold.
    fn gathered(&mut self, generator: &Generator, element: Option<Variable>) -> Option<Typed> {
        let span = generator.span;
        let language = &self.checker.language;
        let body = match generator
            .item
            .map(|item| &self.source.expression(item).kind)
        {
            Some(hir::ExpressionKind::Closure(closure)) => Some(closure),
            _ => None,
        };
        let function = match body.map(|body| body.parameters.len()) {
            None => language.gather,
            Some(1) => language.gather_each,
            Some(_) => language.gather_counted,
        };
        let Some(function) = function else {
            self.not_yet("a generator", span);
            return None;
        };
        let signature = self.signature(function, span)?;
        let iterator = generator.iterator;
        // a range that nothing has said the integer of counts `int`s
        if self.inference.decide(iterator.1, &mut self.checker.thir) == TypeId::ERROR {
            return None;
        }
        let mut values = vec![iterator];
        if let (Some(body), Some(declared)) = (body, signature.parameters.get(1)) {
            let types = self.type_variables(signature.generics.len());
            let source = self.instantiate(signature.parameters.first()?.r#type, &types);
            self.coerce(iterator.1, source, Asker::Nothing, span);
            let mut expected = self.expected_of(&signature, declared.r#type, &types);
            if let Some(expected) = &mut expected {
                expected.result = element.and_then(|element| self.inference.known_type(element));
            }
            values.push(self.closure(body, expected, span));
        }
        let array = self.standard_call(function, &values, span);
        if let Some(element) = element
            && let Some((_, arguments)) = self.inference.named(array.1, self.checker.thir.types())
            && let Some(&found) = arguments.first()
        {
            self.coerce(found, element, Asker::Nothing, span);
        }
        Some(array)
    }
}
