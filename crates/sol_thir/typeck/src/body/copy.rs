//! `value.copy` (GRAMMAR 5.6): an owned value made from a place or a reference.

use ast::Mutable;
use thir::{ExpressionKind, TypeId};
use utils::span::Span;

use super::{BodyChecker, Typed};
use crate::infer::{Shape, View};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// A bit copy of an `AutoCopy` value, however many references it is behind, and an owned `str` of a
    /// text. Nothing else is built yet.
    pub(super) fn copy(&mut self, value: hir::ExpressionId, span: Span) -> Typed {
        let (value, variable) = self.expression(value);
        let (value, variable) = self.peel(value, variable);
        if self.inference.is_error(variable) {
            return self.error_node(span);
        }
        let text = self
            .inference
            .named(variable, self.checker.thir.types())
            .is_some_and(|(def, _)| Some(def) == self.checker.language.str);
        if text && let Some(function) = self.checker.language.copy_str {
            let borrowed = self
                .inference
                .structure(Shape::Reference(Mutable::Immut), vec![variable]);
            let kind = ExpressionKind::Reference {
                mutable: Mutable::Immut,
                operand: value,
            };
            let reference = self.node(kind, span, borrowed);
            return self.standard_call(function, &[reference], span);
        }
        if self.copies_its_bits(variable) {
            return (value, variable);
        }
        self.not_yet("`.copy` of this type", span)
    }

    fn copies_its_bits(&mut self, variable: crate::infer::Variable) -> bool {
        // a number that nothing has sized yet is copied whatever its size
        if matches!(self.inference.view(variable), View::Integer | View::Float) {
            return true;
        }
        let r#type = self.inference.finish(variable, &mut self.checker.thir);
        let auto_copy = self.checker.language.auto_copy;
        r#type != TypeId::ERROR
            && auto_copy.is_some_and(|auto_copy| self.checker.satisfies(r#type, auto_copy))
    }
}
