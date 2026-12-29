//! `if`, loops, `break`, `continue` and `match`, and the type a value that never ends goes with.

use thir::{Arm, ExpressionKind, Loop, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::InternalType;

use super::{Asker, BodyChecker, LoopScope, Typed, pattern::Tested};
use crate::infer::Variable;

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    pub(super) fn never(&mut self) -> TypeId {
        self.primitive(InternalType::Never)
    }

    pub(super) fn is_never(&mut self, variable: Variable) -> bool {
        let never = self.never();
        self.inference.known_type(variable) == Some(never)
    }

    /// The type of a value that is one of two: a side that never ends takes the type of the other.
    pub(super) fn join(&mut self, first: Variable, second: Variable, span: Span) -> Variable {
        if self.is_never(first) {
            return second;
        }
        if self.is_never(second) || self.coerce(second, first, Asker::Branch, span) {
            return first;
        }
        // one fault: what takes the value says nothing about it
        self.inference.known(TypeId::ERROR)
    }

    pub(super) fn known_primitive(&mut self, primitive: InternalType) -> Variable {
        let r#type = self.primitive(primitive);
        self.inference.known(r#type)
    }

    fn condition(&mut self, condition: hir::ExpressionId) -> thir::ExpressionId {
        let (condition, variable) = self.expression(condition);
        let bool = self.known_primitive(InternalType::Bool);
        let span = self.body.expression(condition).span;
        self.coerce(variable, bool, Asker::Condition, span);
        condition
    }

    /// A value nothing takes, which so must be `none`.
    fn discarded(&mut self, value: thir::ExpressionId, variable: Variable) {
        let none = self.known_primitive(InternalType::None);
        let span = self.body.expression(value).span;
        self.coerce(variable, none, Asker::Discarded, span);
    }

    pub(super) fn r#if(
        &mut self,
        condition: hir::ExpressionId,
        then: hir::ExpressionId,
        otherwise: Option<hir::ExpressionId>,
        span: Span,
    ) -> Typed {
        let condition = self.condition(condition);
        let (then, then_variable) = self.expression(then);
        let (otherwise, variable) = match otherwise {
            Some(otherwise) => {
                let (otherwise, variable) = self.expression(otherwise);
                let value_span = self.blamed(otherwise, self.body.expression(otherwise).span);
                let joined = self.join(then_variable, variable, value_span);
                (Some(otherwise), joined)
            }
            None => {
                self.discarded(then, then_variable);
                (None, self.known_primitive(InternalType::None))
            }
        };
        let kind = ExpressionKind::If {
            condition,
            then,
            otherwise,
        };
        self.node(kind, span, variable)
    }

    pub(super) fn r#loop(
        &mut self,
        label: Option<hir::LabelId>,
        body: hir::ExpressionId,
        otherwise: Option<hir::Otherwise>,
        items: bool,
        span: Span,
    ) -> Typed {
        let name = label.map(|label| self.source.label(label).name.clone());
        let id = self.body.alloc_loop(Loop { label: name });
        self.loops.push(LoopScope {
            label,
            id,
            result: None,
            items,
        });
        // a value the body ends in is dropped
        let (body, _) = self.expression(body);
        let result = self.loops.pop().and_then(|scope| scope.result);
        // typed outside the loop, so a `break` in it is one of the loop around
        let (otherwise, result) = match otherwise {
            Some(otherwise) => {
                let (otherwise, variable) = self.expression(otherwise.body);
                let value_span = self.blamed(otherwise, self.body.expression(otherwise).span);
                let result = match result {
                    Some(result) => self.join(result, variable, value_span),
                    None => variable,
                };
                (Some(otherwise), Some(result))
            }
            None => (None, result),
        };
        // without a `break` the loop never ends
        let result = match result {
            Some(result) => result,
            None => self.known_primitive(InternalType::Never),
        };
        let kind = ExpressionKind::Loop {
            id,
            body,
            otherwise,
        };
        self.node(kind, span, result)
    }

    /// The jump of a limited loop to what it does when it wanted more rounds.
    pub(super) fn overrun(&mut self, value: Option<hir::ExpressionId>, span: Span) -> Typed {
        // what `it` is, which only a loop over items has
        if let Some(value) = value {
            self.expression(value);
        }
        let Some(target) = self.target(None) else {
            return self.not_yet("a limit outside a loop", span);
        };
        let target = self.loops[target].id;
        let never = self.never();
        self.typed(ExpressionKind::Overrun { target }, span, never)
    }

    /// Where a `break` or `continue` goes, by its position in the loops around it.
    fn target(&self, label: Option<hir::LabelId>) -> Option<usize> {
        match label {
            Some(label) => self
                .loops
                .iter()
                .rposition(|scope| scope.label == Some(label)),
            None => self.loops.len().checked_sub(1),
        }
    }

    pub(super) fn r#break(
        &mut self,
        label: Option<hir::LabelId>,
        value: Option<hir::ExpressionId>,
        span: Span,
    ) -> Typed {
        let value = value.map(|value| self.expression(value));
        let Some(target) = self.target(label) else {
            return self.not_yet("`break` out of a block", span);
        };
        if self.unrolling == Some(self.loops.len()) {
            return self.not_yet("`break` or `continue` in a `const for`", span);
        }
        let (value, variable, value_span) = match value {
            Some((value, variable)) => (Some(value), variable, self.body.expression(value).span),
            None => (None, self.known_primitive(InternalType::None), span),
        };
        // a value for a loop that gives none is its own fault, which lowering has said
        if !(self.loops[target].items && value.is_some()) {
            let result = match self.loops[target].result {
                Some(result) => self.join(result, variable, value_span),
                None => variable,
            };
            self.loops[target].result = Some(result);
        }

        let kind = ExpressionKind::Break {
            target: self.loops[target].id,
            value,
        };
        let never = self.never();
        self.typed(kind, span, never)
    }

    pub(super) fn r#continue(&mut self, label: Option<hir::LabelId>, span: Span) -> Typed {
        let Some(target) = self.target(label) else {
            return self.not_yet("`continue` out of a block", span);
        };
        if self.unrolling == Some(self.loops.len()) {
            return self.not_yet("`break` or `continue` in a `const for`", span);
        }
        let target = self.loops[target].id;
        let never = self.never();
        self.typed(ExpressionKind::Continue { target }, span, never)
    }

    pub(super) fn r#match(
        &mut self,
        scrutinee: hir::ExpressionId,
        arms: &[hir::Arm],
        span: Span,
    ) -> Typed {
        let (scrutinee, variable) = self.expression(scrutinee);
        let tested = self.tested(variable);
        let mut result = None;
        let arms: Vec<_> = arms
            .iter()
            .map(|arm| self.arm(arm, &tested, &mut result))
            .collect();
        // a `match` without arms has no value
        let result = match result {
            Some(result) => result,
            None => self.known_primitive(InternalType::Never),
        };
        let kind = ExpressionKind::Match {
            scrutinee,
            arms: Arr::from_vec(arms),
        };
        let typed = self.node(kind, span, result);
        self.matches.push(typed.0);
        typed
    }

    /// What the patterns of a `match` see: the value behind every reference, and whether there was one.
    pub(super) fn tested(&mut self, mut variable: Variable) -> Tested {
        let mut reference = None;
        while let Some((mutable, inner)) = self
            .inference
            .reference(variable, self.checker.thir.types())
        {
            // behind one `&` everything is shared
            if reference != Some(ast::Mutable::Immut) {
                reference = Some(mutable);
            }
            variable = inner;
        }
        Tested {
            variable,
            reference,
        }
    }

    fn arm(&mut self, arm: &hir::Arm, tested: &Tested, result: &mut Option<Variable>) -> Arm {
        let pattern = self.pattern(arm.pattern, tested);
        let guard = arm.guard.map(|guard| self.condition(guard));
        let (body, variable) = self.expression(arm.body);
        let span = self.body.expression(body).span;
        *result = Some(match *result {
            Some(result) => self.join(result, variable, span),
            None => variable,
        });
        Arm {
            pattern,
            guard,
            body,
        }
    }
}
