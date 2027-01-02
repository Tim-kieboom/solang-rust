//! Array literals. `[a, b]` is a `[N]T` (GRAMMAR 5.7), which is indexed, measured and looped over as the slice
//! of it. `[dyn]T.[a, b]` (2.4) is a new array, and each item pushed on it from the left. The casts of other
//! types, which `This.[array T]` declares, are not typed yet.

use ast::{ArrayKind, CrateId, Mutable};
use thir::{ExpressionKind, Local, Statement, Type, TypeId};
use utils::collections::{array::Arr, shared_str::SharedStrFactory};
use utils::span::Span;
use vocab::Ident;

use super::{BodyChecker, Typed, facts::Asker};
use crate::fault::TypeFaultKind;
use crate::infer::{Class, Shape, Variable, View};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(CrateId) -> Option<&'a hir::Hir>,
{
    pub(super) fn array_cast(
        &mut self,
        written: &hir::Type,
        items: &[hir::ExpressionId],
        span: Span,
    ) -> Typed {
        let target = self.written_type(written);
        let is_dyn_array = matches!(
            self.checker.thir.types().get(target),
            Type::Named { def, .. } if Some(*def) == self.checker.language.dyn_array
        );
        let push = is_dyn_array
            .then(|| self.array_method(target, "push"))
            .flatten();
        let Some(push) = push else {
            return match target {
                TypeId::ERROR => self.error_node(span),
                _ => self.not_yet("an array of this type", span),
            };
        };

        let (empty, _) = self.default_value(written, span);
        let variable = self.inference.known(target);
        let name = Ident::new(&mut SharedStrFactory::default(), "array", span);
        let local = self.body.alloc_local(Local {
            name,
            mutable: Mutable::Mut,
            r#type: TypeId::ERROR,
            span: Span::new_error(),
            constant: false,
        });
        self.unrolled.push((local, variable));
        let mut statements = vec![Statement::Let {
            local: Some(local),
            initializer: empty,
        }];
        for &item in items {
            let value = self.expression(item);
            let array = self.node(ExpressionKind::Local(local), span, variable).0;
            let argument = hir::Argument {
                name: None,
                value: item,
            };
            let (pushed, _) = self.call_method(
                push,
                (array, target),
                &[],
                (&[argument], Some(&[value])),
                self.body.expression(value.0).span,
            );
            statements.push(Statement::Expression(pushed));
        }
        let tail = self.node(ExpressionKind::Local(local), span, variable).0;
        let block = ExpressionKind::Block {
            statements: Arr::from_vec(statements),
            tail: Some(tail),
        };
        self.node(block, span, variable)
    }

    pub(super) fn array_literal(&mut self, items: &[hir::ExpressionId], span: Span) -> Typed {
        let element = self.inference.unknown(Class::Any);
        if items.is_empty() {
            self.empty_arrays.push((element, span));
        }
        let mut values = Vec::with_capacity(items.len());
        for &item in items {
            let (value, variable) = self.expression(item);
            let at = self.body.expression(value).span;
            values.push(self.coerce_value(value, variable, element, Asker::Nothing, at));
        }
        let length = items.len() as u64;
        let array = self
            .inference
            .structure(Shape::Array(ArrayKind::Fixed(length)), vec![element]);
        self.node(ExpressionKind::Array(Arr::from_vec(values)), span, array)
    }

    pub(super) fn finish_empty_arrays(&mut self) {
        for (element, span) in std::mem::take(&mut self.empty_arrays) {
            if matches!(self.inference.view(element), View::Unknown) {
                self.fault(TypeFaultKind::UntypedEmptyArray, span);
            }
        }
    }

    /// What `variable` holds, when it is a `[N]T` or a `[]T`, which are both used as the slice of all of them.
    pub(super) fn fixed_items(&mut self, variable: Variable) -> Option<Variable> {
        let element = match self.inference.view(variable) {
            View::Holds(Shape::Array(ArrayKind::Fixed(_) | ArrayKind::NoLen), parts) => {
                return parts.first().copied();
            }
            View::Holds(Shape::Counted, parts) => return parts.get(1).copied(),
            View::Known(r#type) => match *self.checker.thir.types().get(r#type) {
                Type::Array {
                    kind: ArrayKind::Fixed(_) | ArrayKind::NoLen,
                    element,
                }
                | Type::Counted { element, .. } => element,
                _ => return None,
            },
            _ => return None,
        };
        Some(self.inference.known(element))
    }

    /// The `[N]T` or `[]T` that `value` is or refers to, with the references around it taken off, and what it
    /// holds.
    pub(super) fn as_fixed_array(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
    ) -> Option<(Typed, Variable)> {
        let mut referred = variable;
        while let Some((_, inner)) = self
            .inference
            .reference(referred, self.checker.thir.types())
        {
            referred = inner;
        }
        let element = self.fixed_items(referred)?;
        Some((self.peel(value, variable), element))
    }

    fn is_boxed_array(&mut self, variable: Variable) -> bool {
        match self.inference.view(variable) {
            View::Holds(shape, _) => matches!(shape, Shape::Array(ArrayKind::NoLen)),
            View::Known(r#type) => matches!(
                self.checker.thir.types().get(r#type),
                Type::Array {
                    kind: ArrayKind::NoLen,
                    ..
                }
            ),
            _ => false,
        }
    }

    /// The slice of all of `array`, a `[N]T` or `[]T` that holds `element`.
    pub(super) fn slice_of_fixed(
        &mut self,
        (array, variable): Typed,
        element: Variable,
        mutable: Mutable,
        span: Span,
    ) -> Typed {
        if mutable.is_mut() && !self.is_mutable_place(array) {
            self.immutable(array);
        }
        // a reference to a `[]T` is one to its elements already; one to a `[N]T` is cast to its slice
        if self.is_boxed_array(variable) {
            let items = self
                .inference
                .structure(Shape::Array(ArrayKind::Unsized), vec![element]);
            let slice = self
                .inference
                .structure(Shape::Reference(mutable), vec![items]);
            let kind = ExpressionKind::Reference {
                mutable,
                operand: array,
            };
            return self.node(kind, span, slice);
        }
        let borrowed = self
            .inference
            .structure(Shape::Reference(mutable), vec![variable]);
        let kind = ExpressionKind::Reference {
            mutable,
            operand: array,
        };
        let (reference, _) = self.node(kind, span, borrowed);
        let items = self
            .inference
            .structure(Shape::Array(ArrayKind::Unsized), vec![element]);
        let slice = self
            .inference
            .structure(Shape::Reference(mutable), vec![items]);
        self.node(ExpressionKind::Cast(reference), span, slice)
    }
}
