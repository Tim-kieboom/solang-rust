//! `Fn{ .. }` and calls of what has a `Fn(..)` type. A closure is a function of its own, whose `this` is the
//! closure; the type of the closure is a struct named by that function.

use ast::{Asyncness, Mutable};
use collect::DefId;
use hir::{CaptureMode, CaptureSource, ClosureKind};
use thir::{Argument, Callable, ExpressionKind, Type, TypeId};
use utils::{collections::array::Arr, collections::shared_str::SharedStrFactory, span::Span};
use vocab::{Ident, InternalType};

use super::{BodyChecker, Context, Typed, call::Parameter};
use crate::{TypeFaultKind, infer::Variable};

/// What the body of a closure reads through its `this`; nothing outside a closure.
#[derive(Debug, Clone, Default)]
pub(crate) struct Captures {
    /// `&` of the type of the closure
    this: Option<TypeId>,
    fields: Vec<Capture>,
}

#[derive(Debug, Clone)]
struct Capture {
    name: Ident,
    /// the type of the field: a reference to the variable
    field: TypeId,
}

#[derive(Default)]
struct Captured {
    fields: Vec<Capture>,
    values: Vec<Argument>,
}

/// What the place a closure is written at asks of it.
pub(super) struct Expected {
    parameters: Vec<TypeId>,
    /// `None` when the body of the closure decides it
    result: Option<TypeId>,
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    pub(super) fn closure(
        &mut self,
        closure: &'a hir::Closure,
        expected: Option<Expected>,
        span: Span,
    ) -> Typed {
        if closure.kind != ClosureKind::Closure || closure.asyncness != Asyncness::Sync {
            return self.not_yet("this closure", span);
        }
        if !self.checker.instance.is_empty() {
            return self.not_yet("a closure in a template", span);
        }
        let Some(source) = self.checker.body_of(closure.body) else {
            return self.error_node(span);
        };
        let def = DefId::nested(closure.body.owner(), closure.body.index());
        let mut names = SharedStrFactory::default();
        let mut parameters = Vec::with_capacity(closure.parameters.len());
        for (position, local) in closure.parameters.iter().enumerate() {
            let local = source.local(*local);
            let written = closure
                .parameter_types
                .get(position)
                .and_then(Option::as_ref);
            let expected = expected
                .as_ref()
                .and_then(|expected| expected.parameters.get(position));
            let r#type = match (written, expected) {
                (Some(written), _) => self.written_type(written),
                (None, Some(expected)) => *expected,
                (None, None) => TypeId::ERROR,
            };
            // with a callee that asks for another number of parameters, the call has its fault
            if written.is_none() && expected.is_none_or(|it| *it == TypeId::ERROR) {
                let counted_wrong = self.expects_other_count(&closure.parameters, position);
                if !counted_wrong {
                    self.fault(TypeFaultKind::CannotInfer, local.name.span);
                }
            }
            parameters.push(thir::Parameter {
                name: local.name.clone(),
                mutable: local.mutable,
                r#type,
            });
        }
        let Some(captured) = self.captured_by(closure, span) else {
            return self.error_node(span);
        };
        let outer = self.checker.signature_of(self.def);
        let (generics, bounds) = outer.map_or_else(Default::default, |it| (it.generics, it.bounds));
        let arguments: Vec<_> = generics
            .iter()
            .enumerate()
            .map(|(index, name)| {
                self.checker.thir.intern(Type::Parameter {
                    index: index as u32,
                    name: name.str.clone(),
                })
            })
            .collect();
        let r#type = self.checker.thir.intern(Type::Named {
            def,
            arguments: Arr::from_vec(arguments),
        });
        let reference = self.checker.thir.intern(Type::Reference {
            mutable: Mutable::Immut,
            inner: r#type,
        });
        let context = Context {
            def: self.def,
            receiver: self.receiver,
            this: None,
            parameters: parameters.iter().map(|it| it.r#type).collect(),
            captures: Captures {
                this: Some(reference),
                fields: captured.fields.clone(),
            },
            lifetimes: self.lifetimes.clone(),
            expected: expected.and_then(|expected| expected.result),
            safety: self.safety,
        };
        let wanted = context.expected;
        let (body, found) = self.checker.check_body(source, context);
        let return_type = wanted.unwrap_or(found);

        let signature = thir::Signature {
            name: Ident::new(&mut names, "closure", span),
            generics,
            bounds,
            receiver: None,
            this: Some(thir::This {
                mutable: Mutable::Immut,
                r#type: reference,
            }),
            parameters: Arr::from_vec(parameters),
            return_type,
            safety: ast::Safety::Safe,
            foreign: None,
            borrowing: None,
        };
        let structure = thir::Struct {
            generics: signature.generics.clone(),
            fields: captured
                .fields
                .iter()
                .map(|capture| thir::Field {
                    name: capture.name.clone(),
                    r#type: capture.field,
                })
                .collect(),
        };
        let item = thir::Item::Closure(thir::Closure {
            signature,
            structure,
        });
        self.checker.thir.insert(def, item);
        self.checker.thir.insert_body(def, body);
        let kind = ExpressionKind::Struct {
            r#struct: def,
            fields: Arr::from_vec(captured.values),
            base: None,
        };
        self.typed(kind, span, r#type)
    }

    /// What `closure` captures: the fields of its type, and what they are made of here.
    fn captured_by(&mut self, closure: &'a hir::Closure, span: Span) -> Option<Captured> {
        let mut captured = Captured::default();
        for (index, capture) in closure.captures.iter().enumerate() {
            if capture.mode != CaptureMode::Inferred {
                self.unsupported("a `move` closure", span);
                return None;
            }
            let ((value, variable), name) = match capture.source {
                CaptureSource::Local(local) => {
                    let Some(&(declared, variable)) = self.locals.get(&local) else {
                        self.unsupported("capturing this", span);
                        return None;
                    };
                    self.read_locals.insert(local);
                    let value = self.node(ExpressionKind::Local(declared), span, variable);
                    (value, self.source.local(local).name.clone())
                }
                CaptureSource::Capture(outer) => {
                    let name = self.captures.fields.get(outer as usize)?.name.clone();
                    (self.capture_read(outer, span), name)
                }
            };
            let r#type = self.inference.decide(variable, &mut self.checker.thir);
            // as in Rust, what is only read is borrowed, also when it is `AutoCopy`
            let field = self.checker.thir.intern(Type::Reference {
                mutable: Mutable::Immut,
                inner: r#type,
            });
            let kind = ExpressionKind::Reference {
                mutable: Mutable::Immut,
                operand: value,
            };
            let value = self.typed(kind, span, field).0;
            captured.values.push(Argument {
                index,
                name: name.clone(),
                value,
            });
            captured.fields.push(Capture { name, field });
        }
        Some(captured)
    }

    /// The captured variable at `index` of the closure that is typed: what the reference refers to that a
    /// field of `this` holds.
    pub(super) fn capture_read(&mut self, index: u32, span: Span) -> Typed {
        let Some(capture) = self.captures.fields.get(index as usize).cloned() else {
            return self.error_node(span);
        };
        let Some(reference) = self.captures.this else {
            return self.error_node(span);
        };
        let Type::Reference { inner, .. } = *self.checker.thir.types().get(reference) else {
            return self.error_node(span);
        };
        let this = self.typed(ExpressionKind::This, span, reference).0;
        let closure = self.typed(ExpressionKind::Dereference(this), span, inner).0;
        let kind = ExpressionKind::Field {
            target: closure,
            index: index as usize,
            name: capture.name.clone(),
        };
        let field = self.typed(kind, span, capture.field).0;
        let Type::Reference { inner, .. } = *self.checker.thir.types().get(capture.field) else {
            return self.error_node(span);
        };
        let read = self.typed(ExpressionKind::Dereference(field), span, inner);
        self.captured_places.insert(read.0);
        read
    }

    /// Whether a parameter past the first is one that the callee has no type for only because it takes fewer.
    fn expects_other_count(&self, parameters: &[hir::LocalId], position: usize) -> bool {
        position > 0
            && position < parameters.len()
            && self.closure_takes.is_some_and(|takes| takes <= position)
    }

    /// The arguments of a call of a function with `signature`: the closures last, since what they take comes
    /// from the types that the other arguments decide.
    pub(super) fn values_for(
        &mut self,
        signature: &thir::Signature,
        types: &[Variable],
        arguments: &[hir::Argument],
    ) -> Vec<Typed> {
        let source = self.source;
        let closure_of = |argument: &hir::Argument| match &source.expression(argument.value).kind {
            hir::ExpressionKind::Closure(closure) => Some(closure),
            _ => None,
        };
        let declared = |position: usize, argument: &hir::Argument| match &argument.name {
            Some(name) => signature
                .parameters
                .iter()
                .find(|parameter| parameter.name.as_str() == name.as_str()),
            None => signature.parameters.get(position),
        };
        if !arguments.iter().any(|it| closure_of(it).is_some()) {
            return self.values(arguments);
        }
        let mut values: Vec<Option<Typed>> = vec![None; arguments.len()];
        for (position, argument) in arguments.iter().enumerate() {
            if closure_of(argument).is_some() {
                continue;
            }
            let typed = self.expression(argument.value);
            if let Some(parameter) = declared(position, argument)
                && self.checker.thir.types().has_parameter(parameter.r#type)
            {
                let wanted = self.instantiate(parameter.r#type, types);
                // a mismatch is said when the arguments are matched
                let _ = self
                    .inference
                    .unify(typed.1, wanted, self.checker.thir.types());
            }
            values[position] = Some(typed);
        }
        for (position, argument) in arguments.iter().enumerate() {
            let Some(closure) = closure_of(argument) else {
                continue;
            };
            let callable = declared(position, argument)
                .and_then(|parameter| self.bound_of(signature, parameter.r#type));
            let expected = callable.map(|callable| {
                let parameters = callable
                    .parameters
                    .iter()
                    .map(|parameter| {
                        let variable = self.instantiate(*parameter, types);
                        self.inference.finish(variable, &mut self.checker.thir)
                    })
                    .collect::<Vec<_>>();
                let result = self.instantiate(callable.result, types);
                Expected {
                    result: self.inference.known_type(result),
                    parameters,
                }
            });
            let outer = std::mem::replace(
                &mut self.closure_takes,
                expected.as_ref().map(|it| it.parameters.len()),
            );
            let span = source.expression(argument.value).span;
            values[position] = Some(self.closure(closure, expected, span));
            self.closure_takes = outer;
        }
        values.into_iter().flatten().collect()
    }

    /// The `Fn(..)` bound of the parameter type `r#type` of `signature`, also behind a reference.
    fn bound_of(&self, signature: &thir::Signature, r#type: TypeId) -> Option<Callable> {
        match self.checker.thir.types().get(r#type) {
            Type::Parameter { index, .. } => {
                signature.bounds.get(*index as usize)?.callable.clone()
            }
            Type::Reference { inner, .. } => self.bound_of(signature, *inner),
            _ => None,
        }
    }

    /// What a value of `r#type` can be called with, in this body.
    fn callable(&mut self, r#type: TypeId) -> Option<Callable> {
        match self.checker.thir.types().get(r#type) {
            Type::Parameter { index, .. } => {
                self.checker.bounds.get(*index as usize)?.callable.clone()
            }
            Type::Reference { inner, .. } => {
                let inner = *inner;
                self.callable(inner)
            }
            Type::Named { def, .. } => match self.checker.thir.item(*def)? {
                thir::Item::Closure(closure) => Some(Callable {
                    parameters: closure
                        .signature
                        .parameters
                        .iter()
                        .map(|it| it.r#type)
                        .collect(),
                    result: closure.signature.return_type,
                }),
                _ => None,
            },
            _ => None,
        }
    }

    /// Holds each argument for a parameter with a `Fn(..)` bound to it, which also decides the type
    /// parameters that only the bound names.
    pub(super) fn match_callables(
        &mut self,
        signature: &thir::Signature,
        types: &[Variable],
        parameters: &[Parameter],
        arguments: &[Argument],
    ) {
        for argument in arguments {
            let Some(declared) = signature.parameters.get(argument.index) else {
                continue;
            };
            let Some(wanted) = self.bound_of(signature, declared.r#type) else {
                continue;
            };
            let Some(parameter) = parameters.get(argument.index) else {
                continue;
            };
            let found = self
                .inference
                .finish(parameter.r#type, &mut self.checker.thir);
            if found == TypeId::ERROR {
                continue;
            }
            let fits = self.callable(found).is_some_and(|found| {
                found.parameters.len() == wanted.parameters.len()
                    && found
                        .parameters
                        .iter()
                        .chain([&found.result])
                        .zip(wanted.parameters.iter().chain([&wanted.result]))
                        .all(|(found, wanted)| {
                            let found = self.inference.known(*found);
                            let wanted = self.instantiate(*wanted, types);
                            self.inference
                                .unify(found, wanted, self.checker.thir.types())
                                .is_ok()
                        })
            });
            if !fits {
                let name = "Fn".into();
                let r#type = self.type_name(found).into();
                let span = self.body.expression(argument.value).span;
                self.fault(TypeFaultKind::BoundNotMet { name, r#type }, span);
            }
        }
    }

    /// `f(..)` where `f` is a local.
    pub(super) fn value_call(
        &mut self,
        callee: hir::ExpressionId,
        arguments: &[hir::Argument],
        span: Span,
    ) -> Typed {
        let (callee, variable) = self.expression(callee);
        let r#type = self.inference.finish(variable, &mut self.checker.thir);
        let Some(callable) = self.callable(r#type) else {
            if r#type == TypeId::ERROR {
                return self.unchecked_call(arguments, span);
            }
            self.unsupported("calling a value", span);
            return self.unchecked_call(arguments, span);
        };
        let mut names = SharedStrFactory::default();
        let parameters: Vec<_> = callable
            .parameters
            .iter()
            .map(|r#type| Parameter {
                name: Ident::new(&mut names, "_", span),
                r#type: self.inference.known(*r#type),
                has_default: false,
            })
            .collect();
        let values = self.values(arguments);
        let arguments = self.match_arguments(None, &parameters, arguments, &values, span);
        let result = if callable.result == TypeId::ERROR {
            self.primitive(InternalType::None)
        } else {
            callable.result
        };
        let kind = ExpressionKind::CallValue { callee, arguments };
        self.typed(kind, span, result)
    }
}
