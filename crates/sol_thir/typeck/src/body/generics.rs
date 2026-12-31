//! Uses of generic functions and structs: each use has a variable for every type parameter, which the written
//! type arguments, the arguments of the call and what is expected of the result decide.

use ast::ArrayKind;
use collect::DefId;
use faults::Faultable;
use thir::{Type, TypeId};
use utils::{collections::array::Arr, span::Span};

use super::{Asker, BodyChecker};
use crate::{
    TypeFault, TypeFaultKind,
    infer::{Class, Shape, Variable},
};

/// A call whose type arguments are written into its node at the end of the body.
pub(super) struct GenericCall {
    expression: thir::ExpressionId,
    /// the function that is called, to say where a bound of it is written
    function: DefId,
    parameters: Vec<Variable>,
    bounds: Vec<thir::Bounds>,
    /// the types of the parameters that are left to their defaults
    omitted: Vec<Variable>,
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
            let (expected, found) = (variables.len(), written.len());
            let at = self.named(span);
            self.fault(TypeFaultKind::TypeArgumentCount { expected, found }, at);
            // nothing is then reported as undecided as well
            for &variable in variables {
                let error = self.inference.known(TypeId::ERROR);
                self.coerce(error, variable, Asker::Nothing, span);
            }
            return;
        }
        for (written, variable) in written.iter().zip(variables) {
            let argument = self.written_type(written);
            let argument = self.inference.known(argument);
            self.coerce(argument, *variable, Asker::Nothing, span);
        }
    }

    /// `r#type` of a generic item, with `parameters` in the place of its type parameters.
    pub(super) fn instantiate(&mut self, r#type: TypeId, parameters: &[Variable]) -> Variable {
        if parameters.is_empty() || !self.checker.thir.types().has_parameter(r#type) {
            return self.inference.known(r#type);
        }
        let types = self.checker.thir.types();
        if let Type::Parameter { index, .. } = types.get(r#type) {
            return match parameters.get(*index as usize) {
                Some(parameter) => *parameter,
                None => self.inference.known(TypeId::ERROR),
            };
        }
        if let Type::Associated { base, associated } = types.get(r#type) {
            let (base, associated) = (*base, *associated);
            let base = self.instantiate(base, parameters);
            // the impl is found by the type: while that is not decided the associated type stays as it is, which
            // nothing fits
            let Some(base) = self.inference.known_type(base) else {
                return self.inference.known(r#type);
            };
            let r#type = self
                .checker
                .thir
                .intern(Type::Associated { base, associated });
            let r#type = self.checker.normalize(r#type);
            return self.inference.known(r#type);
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

    /// Keeps the type arguments of the call at `expression` to write them down at the end.
    pub(super) fn generic_call(
        &mut self,
        expression: thir::ExpressionId,
        function: DefId,
        parameters: Vec<Variable>,
        bounds: Vec<thir::Bounds>,
        omitted: Vec<Variable>,
    ) {
        if !parameters.is_empty() {
            self.calls.push(GenericCall {
                expression,
                function,
                parameters,
                bounds,
                omitted,
            });
        }
    }

    /// Gives the type parameters that nothing has decided the types of their defaults. A number is no decision:
    /// this runs before numbers get their own (O180).
    pub(super) fn decide_by_type_defaults(&mut self) {
        let defaulted: Vec<_> = self
            .calls
            .iter()
            .flat_map(|call| {
                let defaults = call.parameters.iter().zip(&call.bounds);
                defaults.filter_map(|(&variable, bounds)| {
                    let span = self.body.expression(call.expression).span;
                    Some((variable, bounds.default?, call.parameters.clone(), span))
                })
            })
            .collect();
        for (variable, default, parameters, span) in defaulted {
            // one that is decided in part, as `None` or a tuple of numbers, takes the rest from the default
            if self.inference.known_type(variable).is_some() {
                continue;
            }
            let default = self.instantiate(default, &parameters);
            self.coerce(default, variable, Asker::Nothing, span);
        }
    }

    pub(super) fn finish_generics(&mut self, call: GenericCall) {
        let span = self.named(self.body.expression(call.expression).span);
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
            // the default would decide it, once it can (docs/TODO.md)
            let by_default = call.omitted.iter().any(|variable| {
                self.inference.finish(*variable, &mut self.checker.thir) == TypeId::ERROR
            });
            if by_default {
                self.unsupported("a type argument that only a default decides", span);
            } else {
                self.fault(TypeFaultKind::CannotInfer, span);
            }
        }
        for (at, (&argument, bounds)) in arguments.iter().zip(&call.bounds).enumerate() {
            let unsized_type = matches!(
                self.checker.thir.types().get(argument),
                Type::Array {
                    kind: ArrayKind::Unsized,
                    ..
                } | Type::Dyn { .. }
            );
            if unsized_type && bounds.size == thir::Size::Sized {
                self.fault(
                    TypeFaultKind::NotYetSupported {
                        what: "an unsized type for a `Sized` type parameter".into(),
                    },
                    span,
                );
            }
            for &r#trait in &*bounds.traits {
                let of_trait: Vec<_> = bounds
                    .arguments_of(r#trait)
                    .iter()
                    .map(|&it| self.checker.substitute(it, &arguments))
                    .collect();
                if !self.checker.satisfies_with(argument, r#trait, &of_trait) {
                    if Some(r#trait) == self.checker.language.display
                        && self.checker.has_values(argument)
                    {
                        self.unsupported("`Display` of an enum with values", span);
                        continue;
                    }
                    let name = self.checker.name_of(r#trait);
                    let r#type = self.type_name(argument).into();
                    let kind = TypeFaultKind::BoundNotMet { name, r#type };
                    let mut fault = TypeFault::new_error(kind, span);
                    if let Some(written) = self.bound_span(call.function, at, r#trait) {
                        fault = fault.with_label(written, "required by this bound");
                    }
                    let fault = self.offer_impl(fault, argument, r#trait);
                    self.checker.faults.push(fault);
                }
            }
        }
        self.body
            .set_call_generics(call.expression, Arr::from_vec(arguments));
    }
}
