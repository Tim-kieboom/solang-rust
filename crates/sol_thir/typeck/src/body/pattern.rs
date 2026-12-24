//! The patterns of a `match`: wildcards, bindings, literals, ranges and `|` (GRAMMAR 5.6).

use ast::Mutable;
use thir::{PatternKind, Type, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::Literal;

use super::BodyChecker;
use crate::{TypeFaultKind, checks::Requirement, infer::Variable};

/// The value a pattern tests.
pub(super) struct Tested {
    pub(super) variable: Variable,
    /// the value is matched through a reference of this kind, so names bind references
    pub(super) reference: Option<Mutable>,
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    pub(super) fn pattern(&mut self, id: hir::PatternId, tested: &Tested) -> thir::PatternId {
        let source = self.source;
        let pattern = source.pattern(id);
        let span = pattern.span;
        let kind = match &pattern.kind {
            hir::PatternKind::Wild => PatternKind::Wild,
            hir::PatternKind::Binding {
                local,
                mutable,
                sub,
            } => {
                if tested.reference.is_some() && mutable.is_mut() {
                    self.fault(TypeFaultKind::MutBindingInRefMode, span);
                }
                let variable = self.bound(tested);
                let local = self.declare(*local, variable);
                let sub = sub.map(|sub| self.pattern(sub, tested));
                PatternKind::Binding { local, sub }
            }
            hir::PatternKind::Literal(literal) => {
                self.literal_pattern(literal, tested, span);
                PatternKind::Literal(literal.clone())
            }
            hir::PatternKind::Range { start, end, kind } => {
                for literal in [start, end].into_iter().flatten() {
                    self.literal_pattern(literal, tested, span);
                }
                self.requirements
                    .push((tested.variable, Requirement::Ordered, span));
                PatternKind::Range {
                    start: start.clone(),
                    end: end.clone(),
                    kind: *kind,
                }
            }
            hir::PatternKind::Or(patterns) => PatternKind::Or(Arr::from_vec(
                patterns
                    .iter()
                    .map(|pattern| self.pattern(*pattern, tested))
                    .collect(),
            )),
            hir::PatternKind::Error => PatternKind::Error,
            _ => {
                if !self.inference.is_error(tested.variable) {
                    self.unsupported("this pattern", span);
                }
                PatternKind::Error
            }
        };
        let pattern = self.body.alloc_pattern(thir::Pattern {
            kind,
            r#type: TypeId::ERROR,
            span,
        });
        self.pattern_types.push((pattern, tested.variable));
        pattern
    }

    /// The type of a name bound to the tested value.
    fn bound(&mut self, tested: &Tested) -> Variable {
        let (Some(mutable), Some(inner)) =
            (tested.reference, self.inference.known_type(tested.variable))
        else {
            return tested.variable;
        };
        if inner == TypeId::ERROR {
            return tested.variable;
        }
        let reference = self.checker.thir.intern(Type::Reference { mutable, inner });
        self.inference.known(reference)
    }

    fn literal_pattern(&mut self, literal: &Literal, tested: &Tested, span: Span) {
        let Some((mut variable, number)) = self.literal_type(literal, span) else {
            return;
        };
        // a string literal is a `&str`, and the pattern tests the `str`
        if let Some(r#type) = self.inference.known_type(variable)
            && let Type::Reference { inner, .. } = *self.checker.thir.types().get(r#type)
        {
            variable = self.inference.known(inner);
        }
        self.coerce(variable, tested.variable, span);
        if let Some(number) = number {
            self.numbers.push((variable, number, span));
        }
    }
}
