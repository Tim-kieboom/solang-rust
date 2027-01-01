//! `value.copy` (GRAMMAR 5.6): an owned value made from a place or a reference.

use ast::{ArrayKind, Mutable};
use thir::{ExpressionKind, Type, TypeId};
use utils::span::Span;

use super::{BodyChecker, Typed};
use crate::Checker;
use crate::infer::{Shape, View};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// A bit copy of an `AutoClone` value, however many references it is behind, and an owned `str` of a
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
        if let Some(function) = self.checker.language.copy_value
            && self.copies_part_by_part(variable)
        {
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
        self.not_yet("`.copy` of this type", span)
    }

    fn copies_part_by_part(&mut self, variable: crate::infer::Variable) -> bool {
        let r#type = self.inference.finish(variable, &mut self.checker.thir);
        let Some(clone) = self.checker.language.clone else {
            return false;
        };
        r#type != TypeId::ERROR
            && self.checker.satisfies(r#type, clone)
            && self.checker.copy_is_written(r#type, &mut Vec::new())
    }

    fn copies_its_bits(&mut self, variable: crate::infer::Variable) -> bool {
        // a number that nothing has sized yet is copied whatever its size
        if matches!(self.inference.view(variable), View::Integer | View::Float) {
            return true;
        }
        let r#type = self.inference.finish(variable, &mut self.checker.thir);
        let auto_clone = self.checker.language.auto_clone;
        r#type != TypeId::ERROR
            && auto_clone.is_some_and(|auto_clone| self.checker.satisfies(r#type, auto_clone))
    }
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// Whether the copy of `r#type` can be written: what owns memory in another way than a `str` or a
    /// `[dyn]T` does, as a `*T`, is not built yet. `seen` holds the types around it.
    fn copy_is_written(&mut self, r#type: TypeId, seen: &mut Vec<TypeId>) -> bool {
        let str = self.language.str;
        if seen.contains(&r#type)
            || matches!(self.thir.types().get(r#type), Type::Named { def, .. } if Some(*def) == str)
        {
            return true;
        }
        let parts = match self.thir.types().get(r#type) {
            Type::Pointer(_) => return false,
            Type::Array {
                kind: ArrayKind::Fixed(_),
                element,
            } => {
                let element = *element;
                return self
                    .language
                    .auto_clone
                    .is_some_and(|auto_clone| self.satisfies(element, auto_clone));
            }
            Type::Array {
                kind: ArrayKind::Dynamic,
                element,
            } => vec![*element],
            Type::Tuple(parts) => parts.to_vec(),
            Type::Named { .. } => self.parts(r#type),
            _ => return true,
        };
        seen.push(r#type);
        let written = parts
            .into_iter()
            .all(|part| self.copy_is_written(part, seen));
        seen.pop();
        written
    }
}
