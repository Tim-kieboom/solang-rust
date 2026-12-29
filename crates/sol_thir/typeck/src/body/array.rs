//! `[dyn]T.[a, b]` (GRAMMAR 2.4): a new array, and each item pushed on it from the left. The casts of other
//! types, which `This.[array T]` declares, are not typed yet.

use ast::{CrateId, Mutable};
use thir::{ExpressionKind, Local, Statement, Type, TypeId};
use utils::collections::{array::Arr, shared_str::SharedStrFactory};
use utils::span::Span;
use vocab::Ident;

use super::{BodyChecker, Typed};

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
                (&[argument], &[value]),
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
}
