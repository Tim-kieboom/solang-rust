//! `Fn{ .. }` and calls of what has a `Fn(..)` type. A closure is a function of its own, whose `this` is the
//! closure; the type of the closure is a struct named by that function.

use ast::{Asyncness, Mutable};
use collect::DefId;
use hir::{CaptureMode, CaptureSource};
use thir::{Argument, CallKind, Callable, ExpressionKind, Type, TypeId};
use utils::{collections::array::Arr, collections::shared_str::SharedStrFactory, span::Span};
use vocab::{Ident, InternalType};

use super::{
    BodyChecker, Context, Typed,
    call::Parameter,
    usage::{self, Usage},
};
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
    /// the type of the field while the body is checked: a reference to the variable
    field: TypeId,
    /// whether the variable may be changed
    mutable: Mutable,
}

impl Captures {
    /// Whether the body that reads through this is that of a closure.
    pub(crate) fn of_closure(&self) -> bool {
        self.this.is_some()
    }
}

/// How a closure holds a captured variable.
#[derive(Debug, Clone, Copy)]
enum Mode {
    Shared,
    Mutable,
    Value,
}

/// What the place a closure is written at asks of it.
pub(super) struct Expected {
    pub(super) parameters: Vec<TypeId>,
    /// `None` when the body of the closure decides it
    pub(super) result: Option<TypeId>,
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
        if closure.asyncness != Asyncness::Sync {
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
        let mut asked = Vec::with_capacity(closure.parameters.len());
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
                (Some(written), _) => Some(self.written_type(written)),
                (None, Some(expected)) if *expected != TypeId::ERROR => Some(*expected),
                // with a callee that asks for another number of parameters, the call has its fault
                _ if self.expects_other_count(&closure.parameters, position) => Some(TypeId::ERROR),
                _ => None,
            };
            asked.push(r#type);
            parameters.push(thir::Parameter {
                name: local.name.clone(),
                mutable: local.mutable,
                r#type: r#type.unwrap_or(TypeId::ERROR),
            });
        }
        let Some(captured) = self.captured_by(closure, span) else {
            return self.error_node(span);
        };
        let (generics, bounds, arguments) = self.enclosing_generics();
        let r#type = self.checker.thir.intern(Type::Named { def, arguments });
        let reference = self.checker.thir.intern(Type::Reference {
            mutable: Mutable::Immut,
            inner: r#type,
        });
        let context = Context {
            def: self.def,
            receiver: self.receiver,
            this: None,
            parameters: asked.clone(),
            captures: Captures {
                this: Some(reference),
                fields: captured.clone(),
            },
            lifetimes: self.lifetimes.clone(),
            expected: expected.and_then(|expected| expected.result),
            safety: self.safety,
        };
        let wanted = context.expected;
        let faults = self.checker.faults.len();
        let (mut body, found) = self.checker.check_body(source, context);
        // a body with a fault of its own has said why
        let silent = faults == self.checker.faults.len();
        self.decided_parameters(source, closure, &body, &asked, silent, &mut parameters);
        let return_type = wanted.unwrap_or(found);

        let moving = closure
            .captures
            .iter()
            .any(|capture| capture.mode == CaptureMode::Move);
        let (modes, kind) = self.capture_modes(&body, captured.len(), moving);
        let this_type = self.set_modes(&mut body, &captured, &modes, kind, r#type);
        let values = self.captured_values(closure, &captured, &modes, span);

        let signature = thir::Signature {
            name: Ident::new(&mut names, "closure", span),
            generics,
            bounds,
            receiver: None,
            this: Some(thir::This {
                mutable: Mutable::Immut,
                r#type: this_type,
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
                .iter()
                .zip(&values)
                .map(|(capture, value)| thir::Field {
                    name: capture.name.clone(),
                    r#type: self.body.expression(value.value).r#type,
                })
                .collect(),
        };
        let item = thir::Item::Closure(thir::Closure {
            signature,
            structure,
            kind,
            forwards: None,
        });
        self.checker.thir.insert(def, item);
        // the body was checked before the closure was a type that could be asked about
        if this_type == r#type {
            let dropped = self.checker.needs_drop(r#type);
            let copied = self
                .checker
                .language
                .auto_clone
                .is_none_or(|auto_clone| self.checker.satisfies(r#type, auto_clone));
            if !copied {
                body.add_moved(r#type, dropped);
            }
        }
        self.checker.thir.insert_body(def, body);
        let fields = ExpressionKind::Struct {
            r#struct: def,
            fields: Arr::from_vec(values),
            base: None,
        };
        self.typed(fields, span, r#type)
    }

    /// Gives each parameter that the body decides the type found there.
    fn decided_parameters(
        &mut self,
        source: &'a hir::Body,
        closure: &'a hir::Closure,
        body: &thir::Body,
        asked: &[Option<TypeId>],
        silent: bool,
        parameters: &mut [thir::Parameter],
    ) {
        for (position, (parameter, local)) in
            parameters.iter_mut().zip(body.parameters()).enumerate()
        {
            if asked.get(position).is_none_or(Option::is_some) {
                continue;
            }
            parameter.r#type = body.local(*local).r#type;
            if parameter.r#type == TypeId::ERROR && silent {
                let span = source.local(closure.parameters[position]).name.span;
                self.fault(TypeFaultKind::CannotInfer, span);
            }
        }
    }

    /// The type parameters of the function around a closure, which its type has too.
    pub(super) fn enclosing_generics(&mut self) -> (Arr<Ident>, Arr<thir::Bounds>, Arr<TypeId>) {
        let outer = self.checker.signature_of(self.def);
        let (generics, bounds) = outer.map_or_else(Default::default, |it| (it.generics, it.bounds));
        let arguments = generics
            .iter()
            .enumerate()
            .map(|(index, name)| {
                self.checker.thir.intern(Type::Parameter {
                    index: index as u32,
                    name: name.str.clone(),
                })
            })
            .collect();
        (generics, bounds, arguments)
    }

    /// What `closure` captures, as its body reads it: through a reference.
    fn captured_by(&mut self, closure: &'a hir::Closure, span: Span) -> Option<Vec<Capture>> {
        let mut captured = Vec::with_capacity(closure.captures.len());
        for capture in &closure.captures {
            if capture.mode == CaptureMode::Weak {
                self.unsupported("a `weak` capture", span);
                return None;
            }
            let (name, r#type, mutable) = match capture.source {
                CaptureSource::Local(local) => {
                    let Some(&(declared, variable)) = self.locals.get(&local) else {
                        self.unsupported("capturing this", span);
                        return None;
                    };
                    self.read_locals.insert(local);
                    let r#type = self.inference.decide(variable, &mut self.checker.thir);
                    let mutable = self.body.local(declared).mutable;
                    (self.source.local(local).name.clone(), r#type, mutable)
                }
                CaptureSource::This => {
                    let Some(this) = &self.this else {
                        self.unsupported("capturing this", span);
                        return None;
                    };
                    let mutable = this.mutable;
                    let mut names = SharedStrFactory::default();
                    (Ident::new(&mut names, "this", span), this.r#type, mutable)
                }
                CaptureSource::Capture(outer) => {
                    let outer = self.captures.fields.get(outer as usize)?;
                    let Type::Reference { inner, .. } = *self.checker.thir.types().get(outer.field)
                    else {
                        return None;
                    };
                    (outer.name.clone(), inner, outer.mutable)
                }
            };
            let field = self.checker.thir.intern(Type::Reference {
                mutable: Mutable::Immut,
                inner: r#type,
            });
            captured.push(Capture {
                name,
                field,
                mutable,
            });
        }
        Some(captured)
    }

    /// How each of the `count` captures of `body` is held, and how the closure is called for that.
    fn capture_modes(
        &mut self,
        body: &thir::Body,
        count: usize,
        moving: bool,
    ) -> (Vec<Mode>, CallKind) {
        let checker = &mut *self.checker;
        let found = {
            let mut moved = Vec::new();
            for expression in body.expressions() {
                if body.is_moved(expression.r#type) {
                    moved.push(expression.r#type);
                }
            }
            let mut is_moved = |r#type| moved.contains(&r#type);
            usage::of(body, checker.thir.types(), &mut is_moved).1
        };
        let mut kind = CallKind::Fn;
        let modes = (0..count)
            .map(|index| {
                let used = found.get(&index).copied().unwrap_or_default();
                kind = kind.max(match used {
                    Usage::Read => CallKind::Fn,
                    Usage::Change => CallKind::FnMut,
                    Usage::Move => CallKind::FnOnce,
                });
                match used {
                    _ if moving => Mode::Value,
                    Usage::Read => Mode::Shared,
                    Usage::Change => Mode::Mutable,
                    Usage::Move => Mode::Value,
                }
            })
            .collect();
        (modes, kind)
    }

    /// Rewrites the reads of `body` for how each capture is held, and gives the type of `this`.
    fn set_modes(
        &mut self,
        body: &mut thir::Body,
        captured: &[Capture],
        modes: &[Mode],
        kind: CallKind,
        closure: TypeId,
    ) -> TypeId {
        let this_type = match kind {
            CallKind::Fn => self.checker.thir.intern(Type::Reference {
                mutable: Mutable::Immut,
                inner: closure,
            }),
            CallKind::FnMut => self.checker.thir.intern(Type::Reference {
                mutable: Mutable::Mut,
                inner: closure,
            }),
            CallKind::FnOnce => closure,
        };
        let reads = {
            let mut is_moved = |_| false;
            usage::of(body, self.checker.thir.types(), &mut is_moved).0
        };
        for read in reads {
            let (Some(capture), Some(mode)) = (captured.get(read.index), modes.get(read.index))
            else {
                continue;
            };
            let Type::Reference { inner, .. } = *self.checker.thir.types().get(capture.field)
            else {
                continue;
            };
            if kind == CallKind::FnOnce {
                body.set_expression_kind(read.closure, ExpressionKind::This);
            }
            body.set_expression_type(read.this, this_type);
            match mode {
                Mode::Shared => (),
                Mode::Mutable => {
                    let field = self.checker.thir.intern(Type::Reference {
                        mutable: Mutable::Mut,
                        inner,
                    });
                    body.set_expression_type(read.field, field);
                }
                Mode::Value => {
                    let field = ExpressionKind::Field {
                        target: read.closure,
                        index: read.index,
                        name: capture.name.clone(),
                    };
                    body.set_expression_kind(read.read, field);
                }
            }
        }
        this_type
    }

    /// What the fields of the closure are made of here.
    fn captured_values(
        &mut self,
        closure: &'a hir::Closure,
        captured: &[Capture],
        modes: &[Mode],
        span: Span,
    ) -> Vec<Argument> {
        let mut values = Vec::with_capacity(captured.len());
        for (index, ((source, capture), mode)) in
            closure.captures.iter().zip(captured).zip(modes).enumerate()
        {
            let (value, variable) = match source.source {
                CaptureSource::Local(local) => match self.locals.get(&local) {
                    Some(&(declared, variable)) => {
                        self.node(ExpressionKind::Local(declared), span, variable)
                    }
                    None => self.error_node(span),
                },
                CaptureSource::This => self.this_read(span),
                CaptureSource::Capture(outer) => self.capture_read(outer, span),
            };
            let mutable = match mode {
                Mode::Shared => Some(Mutable::Immut),
                Mode::Mutable => Some(Mutable::Mut),
                Mode::Value => None,
            };
            let value = match mutable {
                None => value,
                Some(mutable) => {
                    if mutable.is_mut() {
                        self.make_mutable(value);
                    }
                    let inner = self.inference.finish(variable, &mut self.checker.thir);
                    let reference = self.checker.thir.intern(Type::Reference { mutable, inner });
                    let kind = ExpressionKind::Reference {
                        mutable,
                        operand: value,
                    };
                    self.typed(kind, span, reference).0
                }
            };
            values.push(Argument {
                index,
                name: capture.name.clone(),
                value,
            });
        }
        values
    }

    /// `this` of the method that is typed.
    fn this_read(&mut self, span: Span) -> Typed {
        match &self.this {
            Some(this) => {
                let r#type = this.r#type;
                self.typed(ExpressionKind::This, span, r#type)
            }
            None => self.error_node(span),
        }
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
        self.captured_places.insert(read.0, capture.mutable);
        read
    }

    /// Whether a parameter past the first is one that the callee has no type for only because it takes fewer.
    fn expects_other_count(&self, parameters: &[hir::LocalId], position: usize) -> bool {
        position > 0
            && position < parameters.len()
            && self.closure_takes.is_some_and(|takes| takes <= position)
    }

    /// What a parameter of the type `declared` asks of a closure, by the bounds of `signature`.
    pub(super) fn expected_of(
        &mut self,
        signature: &thir::Signature,
        declared: TypeId,
        types: &[Variable],
    ) -> Option<Expected> {
        let callable = self.bound_of(signature, declared)?;

        let parameters = callable
            .parameters
            .iter()
            .map(|parameter| {
                let variable = self.instantiate(*parameter, types);
                self.inference.finish(variable, &mut self.checker.thir)
            })
            .collect::<Vec<_>>();
        let result = self.instantiate(callable.result, types);
        Some(Expected {
            result: self.inference.known_type(result),
            parameters,
        })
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
        let is_path = |argument: &hir::Argument| {
            matches!(
                source.expression(argument.value).kind,
                hir::ExpressionKind::Path(_) | hir::ExpressionKind::CastFunction(_)
            )
        };
        let declared = |position: usize, argument: &hir::Argument| match &argument.name {
            Some(name) => signature
                .parameters
                .iter()
                .find(|parameter| parameter.name.as_str() == name.as_str()),
            None => signature.parameters.get(position),
        };
        // a closure, and a name that may be that of a generic function
        let late: Vec<_> = arguments
            .iter()
            .enumerate()
            .map(|(position, argument)| {
                closure_of(argument).is_some()
                    || is_path(argument)
                        && declared(position, argument)
                            .and_then(|it| self.bound_of(signature, it.r#type))
                            .is_some()
            })
            .collect();
        if !late.contains(&true) {
            return self.values(arguments);
        }
        let mut values: Vec<Option<Typed>> = vec![None; arguments.len()];
        for (position, argument) in arguments.iter().enumerate() {
            if late[position] {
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
            if !late[position] {
                continue;
            }
            let expected = declared(position, argument)
                .and_then(|parameter| self.expected_of(signature, parameter.r#type, types));
            let Some(closure) = closure_of(argument) else {
                self.wanted_value = expected;
                values[position] = Some(self.expression(argument.value));
                self.wanted_value = None;
                continue;
            };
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
            Type::Opaque {
                function,
                arguments,
                ..
            } => {
                let arguments = arguments.clone();
                let mut callable = self.checker.opaques.get(function)?.callable.clone()?;
                callable.parameters = Arr::from_vec(
                    callable
                        .parameters
                        .iter()
                        .map(|&it| self.checker.substitute(it, &arguments))
                        .collect(),
                );
                callable.result = self.checker.substitute(callable.result, &arguments);
                Some(callable)
            }
            Type::Named { def, .. } => match self.checker.thir.item(*def)? {
                thir::Item::Closure(closure) => Some(Callable {
                    kind: closure.kind,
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
            let fits = self.fits(found, &wanted, types);
            if !fits {
                let name = "Fn".into();
                let r#type = self.type_name(found).into();
                let span = self.body.expression(argument.value).span;
                self.fault(TypeFaultKind::BoundNotMet { name, r#type }, span);
            }
        }
    }

    /// Whether a value of `found` can be called as `wanted` asks, whose types count into `types`.
    fn fits(&mut self, found: TypeId, wanted: &Callable, types: &[Variable]) -> bool {
        self.callable(found).is_some_and(|found| {
            found.kind <= wanted.kind
                && found.parameters.len() == wanted.parameters.len()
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
        })
    }

    /// Notes that the `impl` result is made by `root`, so that a closure there takes its types from the bound.
    pub(super) fn expect_result(&mut self, root: hir::ExpressionId) {
        self.promised = self
            .checker
            .opaques
            .get(&self.def)
            .and_then(|it| it.callable.clone());
        if self.promised.is_some() {
            self.note_result(root);
        }
    }

    /// Notes the expressions that `value` gets its value from.
    pub(super) fn note_result(&mut self, value: hir::ExpressionId) {
        self.results.insert(value);
        match &self.source.expression(value).kind {
            hir::ExpressionKind::Block(block) => {
                if let Some(tail) = block.tail {
                    self.note_result(tail);
                }
            }
            hir::ExpressionKind::If {
                then, otherwise, ..
            } => {
                let (then, otherwise) = (*then, *otherwise);
                self.note_result(then);
                if let Some(otherwise) = otherwise {
                    self.note_result(otherwise);
                }
            }
            _ => (),
        }
    }

    /// Holds `hidden`, what stands behind the `impl` result, to the `Fn(..)` among its bounds.
    pub(super) fn promised_callable(&mut self, hidden: TypeId, span: Span) {
        let Some(wanted) = self
            .checker
            .opaques
            .get(&self.def)
            .and_then(|it| it.callable.clone())
        else {
            return;
        };
        // a parameter of the function is itself here
        if hidden != TypeId::ERROR && !self.fits(hidden, &wanted, &[]) {
            let name = "Fn".into();
            let r#type = self.type_name(hidden).into();
            self.fault(TypeFaultKind::BoundNotMet { name, r#type }, span);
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
        let (callee, r#type) = self.auto_dereferenced(callee, variable);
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
        if callable.kind == CallKind::FnMut {
            self.make_mutable(callee);
            if !self.is_mutable_place(callee) {
                self.immutable(callee);
            }
        }
        let kind = ExpressionKind::CallValue {
            kind: callable.kind,
            callee,
            arguments,
        };
        self.typed(kind, span, result)
    }
}
