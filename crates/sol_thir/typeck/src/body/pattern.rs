//! The patterns of a `match`: wildcards, bindings, literals, ranges and `|` (GRAMMAR 5.6).

use ast::Mutable;
use thir::{PatternKind, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::Literal;

use super::{Asker, BodyChecker};
use crate::{
    TypeFaultKind,
    checks::Requirement,
    infer::{Shape, Variable},
};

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
        // a pattern that takes a value apart does so to what a reference refers to; a name binds the reference
        let takes_apart = matches!(
            pattern.kind,
            hir::PatternKind::Literal(_)
                | hir::PatternKind::Range { .. }
                | hir::PatternKind::Or(_)
                | hir::PatternKind::Tuple(_)
                | hir::PatternKind::Path { .. }
        );
        if takes_apart
            && let Some((mutable, inner)) = self
                .inference
                .reference(tested.variable, self.checker.thir.types())
        {
            let inside = Tested {
                variable: inner,
                // behind one `&` everything is shared
                reference: match tested.reference {
                    Some(Mutable::Immut) => tested.reference,
                    _ => Some(mutable),
                },
            };
            let inner = self.pattern(id, &inside);
            return self.typed_pattern(PatternKind::Deref(inner), tested.variable, span);
        }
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
                // the alternatives of an or-pattern share a name, and so its type
                let local = match self.locals.get(local) {
                    Some(&(declared, first)) => {
                        self.coerce(variable, first, Asker::Nothing, span);
                        declared
                    }
                    None => self.declare(*local, variable),
                };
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
            hir::PatternKind::Tuple(patterns) => self.tuple_pattern(patterns, tested, span),
            hir::PatternKind::Path {
                path,
                inferred,
                fields,
            } => self.variant_pattern(path, *inferred, fields.as_ref(), tested, span),
            _ => {
                if !self.inference.is_error(tested.variable) {
                    self.unsupported("this pattern", span);
                }
                PatternKind::Error
            }
        };
        self.typed_pattern(kind, tested.variable, span)
    }

    /// The pattern node of `kind`, whose type is that of `variable` once everything is known.
    fn typed_pattern(
        &mut self,
        kind: PatternKind,
        variable: Variable,
        span: Span,
    ) -> thir::PatternId {
        let pattern = self.body.alloc_pattern(thir::Pattern {
            kind,
            r#type: TypeId::ERROR,
            span,
        });
        self.pattern_types.push((pattern, variable));
        pattern
    }

    /// The type of a name bound to the tested value.
    pub(super) fn bound(&mut self, tested: &Tested) -> Variable {
        let Some(mutable) = tested.reference else {
            return tested.variable;
        };
        if self.inference.is_error(tested.variable) {
            return tested.variable;
        }
        self.inference
            .structure(Shape::Reference(mutable), vec![tested.variable])
    }

    fn literal_pattern(&mut self, literal: &Literal, tested: &Tested, span: Span) {
        let Some((mut variable, number)) = self.literal_type(literal, span) else {
            return;
        };
        // a string literal is a `&str`, and the pattern tests the `str`
        if let Some((_, inner)) = self
            .inference
            .reference(variable, self.checker.thir.types())
        {
            variable = inner;
        }
        self.coerce(variable, tested.variable, Asker::Nothing, span);
        if let Some(number) = number {
            self.numbers.push((variable, number, span));
        }
    }
}
