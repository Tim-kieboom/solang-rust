//! A function named where a value is wanted (GRAMMAR 5.25, O14): a closure that captures nothing and hands its
//! arguments to that function.

use ast::Mutable;
use collect::DefId;
use thir::{CallKind, ExpressionKind, Type, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::Span,
};
use vocab::Ident;

use super::{BodyChecker, Typed, closure::Expected};
use crate::{fault::TypeFaultKind, infer::Variable};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// `function` as a value. `receiver` is the type that a method is named through (`Point.read`).
    pub(super) fn function_value(
        &mut self,
        function: DefId,
        receiver: Option<TypeId>,
        span: Span,
    ) -> Typed {
        // what is expected of this value, not of one inside it
        let wanted = self.wanted_value.take();
        let Some(signature) = self.signature(function, span) else {
            return self.error_node(span);
        };
        if signature.safety == ast::Safety::Unsafe || signature.foreign.is_some() {
            return self.not_yet("an `unsafe` or foreign function as a value", span);
        }
        if self.builtin(function, &signature).is_some() {
            return self.not_yet("a built-in function as a value", span);
        }
        if !self.checker.instance.is_empty() {
            return self.not_yet("a function as a value in a template", span);
        }
        let types = self.type_variables(signature.generics.len());
        if let (Some(receiver), Some(declared)) = (receiver, signature.receiver)
            && !types.is_empty()
        {
            self.head(receiver, declared, &types, span);
        }
        let declared: Vec<_> = signature
            .this
            .iter()
            .map(|this| this.r#type)
            .chain(signature.parameters.iter().map(|it| it.r#type))
            .collect();
        let parameters: Vec<_> = declared
            .iter()
            .map(|r#type| self.instantiate(*r#type, &types))
            .collect();
        let result = self.instantiate(signature.return_type, &types);
        if let Some(wanted) = wanted {
            self.expect_of_value(wanted, &parameters, result);
        }
        let parameters: Vec<_> = parameters
            .into_iter()
            .map(|variable| self.inference.finish(variable, &mut self.checker.thir))
            .collect();
        let return_type = self.inference.finish(result, &mut self.checker.thir);
        let forwards = thir::Forward::Function {
            function,
            generics: types
                .iter()
                .map(|variable| self.inference.finish(*variable, &mut self.checker.thir))
                .collect(),
        };
        let made = self.forwarding_closure(forwards, parameters, return_type, span);
        self.generic_call(
            made.0,
            function,
            types,
            signature.bounds.to_vec(),
            Vec::new(),
        );
        made
    }

    /// `T.` as a value: what `T.()` or `T.(value)` does, by what the place asks for.
    pub(super) fn cast_value(&mut self, written: &hir::Type, span: Span) -> Typed {
        let Some(wanted) = self.wanted_value.take() else {
            self.fault(TypeFaultKind::CannotInfer, span);
            return self.error_node(span);
        };
        let takes = wanted.parameters.len().min(1);
        let target = self.cast_target(written, takes, span);
        if target == TypeId::ERROR {
            return self.error_node(span);
        }
        let from = wanted.parameters.first().copied();
        if from == Some(TypeId::ERROR) {
            self.fault(TypeFaultKind::CannotInfer, span);
            return self.error_node(span);
        }
        let casts = self.checker.casts(target, takes);
        let cast = casts.iter().copied().find(|&cast| {
            self.checker.signature_of(cast).is_some_and(|signature| {
                match (signature.parameters.first(), from) {
                    (Some(one), Some(from)) => {
                        self.checker.matches(one.r#type, from, &mut Vec::new())
                    }
                    _ => true,
                }
            })
        });
        if let Some(cast) = cast {
            self.may_call_cast(cast, target, span);
            self.wanted_value = Some(wanted);
            return self.function_value(cast, Some(target), span);
        }
        let converts = |r#type| self.numeric(r#type).is_some() || self.is_char(r#type);
        match from {
            Some(from) if casts.is_empty() && converts(from) && converts(target) => {
                let source = self.inference.known(from);
                self.casts.push((source, target, span));
                self.forwarding_closure(thir::Forward::Cast, vec![from], target, span)
            }
            _ => self.not_yet("this cast as a value", span),
        }
    }

    /// Holds the parameters and the result of a function to what the place asks, which decides its type
    /// parameters. What does not fit is said when the bound is held to.
    fn expect_of_value(&mut self, wanted: Expected, parameters: &[Variable], result: Variable) {
        let asked = wanted.parameters.into_iter().zip(parameters);
        for (wanted, &parameter) in asked.filter(|(wanted, _)| *wanted != TypeId::ERROR) {
            let wanted = self.inference.known(wanted);
            let _ = self
                .inference
                .unify(parameter, wanted, self.checker.thir.types());
        }
        if let Some(wanted) = wanted.result {
            let wanted = self.inference.known(wanted);
            let _ = self
                .inference
                .unify(result, wanted, self.checker.thir.types());
        }
    }

    /// The closure that `forwards` to a function, and a value of it.
    fn forwarding_closure(
        &mut self,
        forwards: thir::Forward,
        parameters: Vec<TypeId>,
        return_type: TypeId,
        span: Span,
    ) -> Typed {
        // counted down from the end, where the numbers of bodies do not reach
        let mut number = u32::MAX;
        while self
            .checker
            .thir
            .item(DefId::nested(self.def, number))
            .is_some()
        {
            number -= 1;
        }
        let def = DefId::nested(self.def, number);
        let (generics, bounds, arguments) = self.enclosing_generics();
        let r#type = self.checker.thir.intern(Type::Named { def, arguments });
        let this = self.checker.thir.intern(Type::Reference {
            mutable: Mutable::Immut,
            inner: r#type,
        });
        let mut names = SharedStrFactory::default();
        let parameters = parameters
            .into_iter()
            .enumerate()
            .map(|(position, r#type)| thir::Parameter {
                name: Ident::new(&mut names, &format!("part{position}"), span),
                mutable: Mutable::Immut,
                r#type,
            })
            .collect();
        let signature = thir::Signature {
            name: Ident::new(&mut names, "closure", span),
            generics: generics.clone(),
            bounds,
            receiver: None,
            this: Some(thir::This {
                mutable: Mutable::Immut,
                r#type: this,
            }),
            parameters,
            return_type,
            safety: ast::Safety::Safe,
            foreign: None,
            borrowing: None,
        };
        let structure = thir::Struct {
            generics,
            fields: Default::default(),
        };
        let item = thir::Item::Closure(thir::Closure {
            signature,
            structure,
            kind: CallKind::Fn,
            forwards: Some(forwards),
        });
        self.checker.thir.insert(def, item);
        let value = ExpressionKind::Struct {
            r#struct: def,
            fields: Arr::default(),
            base: None,
        };
        self.typed(value, span, r#type)
    }
}
