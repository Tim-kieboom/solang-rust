//! Uses of generic functions and structs: each use has a variable for every type parameter, which the written
//! type arguments, the arguments of the call and what is expected of the result decide.

use ast::ArrayKind;
use thir::{Type, TypeId};
use utils::{collections::array::Arr, span::Span};

use super::BodyChecker;
use crate::{
    TypeFaultKind,
    infer::{Class, Shape, Variable},
};

/// A call whose type arguments are written into its node at the end of the body.
pub(super) struct GenericCall {
    expression: thir::ExpressionId,
    parameters: Vec<Variable>,
    /// which of them may stand for an unsized type
    maybe_sized: Vec<bool>,
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// A variable for each of `count` type parameters.
    pub(super) fn type_variables(&mut self, count: usize) -> Vec<Variable> {
        (0..count)
            .map(|_| self.inference.unknown(Class::Any))
            .collect()
    }

    /// Makes `variables` what the type arguments `written` say.
    pub(super) fn type_arguments(
        &mut self,
        written: &[hir::Type],
        variables: &[Variable],
        span: Span,
    ) {
        if written.is_empty() {
            return;
        }
        if written.len() != variables.len() {
            self.unsupported(
                "this number of type arguments (GRAMMAR has no fault name for it)",
                span,
            );
            return;
        }
        for (written, variable) in written.iter().zip(variables) {
            let argument = self.checker.lower_type(written, self.receiver);
            let argument = self.inference.known(argument);
            self.coerce(argument, *variable, span);
        }
    }

    /// `r#type` of a generic item, with `parameters` in the place of its type parameters.
    pub(super) fn instantiate(&mut self, r#type: TypeId, parameters: &[Variable]) -> Variable {
        if parameters.is_empty() || !self.has_parameter(r#type) {
            return self.inference.known(r#type);
        }
        let types = self.checker.thir.types();
        if let Type::Parameter { index, .. } = types.get(r#type) {
            return match parameters.get(*index as usize) {
                Some(parameter) => *parameter,
                None => self.inference.known(TypeId::ERROR),
            };
        }
        let Some((shape, parts)) = Shape::of(types.get(r#type)) else {
            return self.inference.known(r#type);
        };
        let parts = parts
            .into_iter()
            .map(|part| self.instantiate(part, parameters))
            .collect();
        self.inference.structure(shape, parts)
    }

    fn has_parameter(&self, r#type: TypeId) -> bool {
        let found = self.checker.thir.types().get(r#type);
        matches!(found, Type::Parameter { .. })
            || Shape::of(found)
                .is_some_and(|(_, parts)| parts.iter().any(|part| self.has_parameter(*part)))
    }

    /// Keeps the type arguments of the call at `expression` to write them down at the end.
    pub(super) fn generic_call(
        &mut self,
        expression: thir::ExpressionId,
        parameters: Vec<Variable>,
        maybe_sized: Vec<bool>,
    ) {
        if !parameters.is_empty() {
            self.calls.push(GenericCall {
                expression,
                parameters,
                maybe_sized,
            });
        }
    }

    pub(super) fn finish_generics(&mut self, call: GenericCall) {
        let span = self.body.expression(call.expression).span;
        let arguments: Vec<_> = call
            .parameters
            .iter()
            .map(|variable| self.inference.finish(*variable, &mut self.checker.thir))
            .collect();
        // one that is the wrong type has its fault already
        let undecided = call
            .parameters
            .iter()
            .zip(&arguments)
            .any(|(variable, argument)| {
                *argument == TypeId::ERROR && !self.inference.is_error(*variable)
            });
        if undecided {
            self.unsupported(
                "a type argument that nothing decides (GRAMMAR has no fault name for it)",
                span,
            );
        }
        for (argument, maybe_sized) in arguments.iter().zip(&call.maybe_sized) {
            let unsized_type = matches!(
                self.checker.thir.types().get(*argument),
                Type::Array {
                    kind: ArrayKind::Unsized,
                    ..
                }
            );
            if unsized_type && !maybe_sized {
                self.fault(
                    TypeFaultKind::NotYetSupported {
                        what: "an unsized type for a `Sized` type parameter".into(),
                    },
                    span,
                );
            }
        }
        self.body
            .set_call_generics(call.expression, Arr::from_vec(arguments));
    }
}
