//! `match`, and the tests `is` and `?` make: the arms are tried in order, each one testing its pattern, binding its names and then
//! testing its guard. A value that no arm takes is unreachable: typeck checked that there is none.

use ast::{BinaryOperatorKind, Mutable, RangeKind};
use mir::{BlockId, Operand, Owner, Place, Projection, Rvalue, SwitchCase, TerminatorKind};
use thir::{Arm, ExpressionId, ExpressionKind, PatternId, PatternKind, Type, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::{Ident, InternalType, Literal};

use crate::body::{Builder, Lowered, Stop};

/// Which names of a pattern to declare.
#[derive(Clone, Copy)]
pub(crate) enum Binding {
    /// each of them, where there is no guard
    All,
    /// before a guard: those that would move are only looked at
    Guard,
    /// once the guard holds: those that move
    Moved,
}

/// The value the patterns of a `match` test, behind the references it is matched through.
pub(crate) struct Tested {
    pub(crate) place: Place,
}

impl Tested {
    /// The field at `index` of the value, once it is known to be the variant `variant`.
    fn field(&self, variant: usize, name: &Ident, index: usize, owner: Owner) -> Self {
        let mut place = self.place.clone();
        place.projections.push(Projection::Variant {
            variant,
            name: name.clone(),
            index,
            owner,
        });
        Self { place }
    }
}

impl Builder<'_> {
    pub(crate) fn r#match(
        &mut self,
        destination: Option<Place>,
        scrutinee: ExpressionId,
        arms: &[Arm],
        span: Span,
    ) -> Lowered<()> {
        let tested = self.tested(scrutinee, arms)?;
        let mut join = None;
        for arm in arms {
            // where the arm is left for the next one; `None` while nothing can make it do so
            let mut fail = None;
            self.test(arm.pattern, &tested, &mut fail)?;
            // the names and the guard of the arm have a scope, which a guard that fails leaves too
            self.scopes.push(Vec::new());
            let result = self.arm(arm, &tested, destination.clone(), &mut fail);
            let locals = self.scopes.pop().unwrap_or_default();
            if result.is_ok() {
                self.end_storage(&locals, span);
            }
            self.join(&mut join, result, span)?;
            match fail {
                Some(next) => {
                    self.block = next;
                    if arm.guard.is_some() {
                        self.end_storage(&locals, span);
                    }
                }
                // the arms after one that takes everything are never tried
                None => return self.go_on_in(join),
            }
        }
        self.terminate(TerminatorKind::Unreachable, span);
        self.go_on_in(join)
    }

    /// The place the scrutinee is in. A local that a guard may write is copied first.
    pub(crate) fn tested(&mut self, scrutinee: ExpressionId, arms: &[Arm]) -> Lowered<Tested> {
        let expression = self.checked(scrutinee)?;
        let (mut r#type, span) = (expression.r#type, expression.span);
        let guard_writes = self.may_be_written(scrutinee)
            && arms
                .iter()
                .filter_map(|arm| arm.guard)
                .any(|guard| self.may_write(guard));
        // the copy that a guard needs would drop what the place drops too
        if guard_writes && self.source.is_dropped(r#type) {
            return Err(Stop::Unsupported);
        }
        // matching a place moves nothing: the names that are bound do
        let mut place = match self.operand(scrutinee)? {
            Operand::Copy(place) | Operand::Move(place) if !guard_writes => place,
            value => {
                let value = match value {
                    Operand::Move(place) => Operand::Copy(place),
                    value => value,
                };
                let temporary = Place::local(self.temporary(r#type, span));
                self.assign(temporary.clone(), Rvalue::Use(value), span);
                temporary
            }
        };
        while let Type::Reference { inner, .. } = *self.thir.types().get(r#type) {
            place.projections.push(Projection::Dereference);
            r#type = inner;
        }
        Ok(Tested { place })
    }

    /// Whether something that runs while the value of `id` is matched could write it: a local that is not
    /// `mut` and the result of a call cannot be.
    fn may_be_written(&self, id: ExpressionId) -> bool {
        let expression = self.source.expression(id);
        match &expression.kind {
            ExpressionKind::Local(local) => {
                self.source.local(*local).mutable.is_mut()
                    || matches!(
                        self.thir.types().get(expression.r#type),
                        Type::Reference { mutable, .. } if mutable.is_mut()
                    )
            }
            ExpressionKind::Call { .. } => false,
            _ => true,
        }
    }

    /// Goes on when the pattern takes the value, and to `fail` when not.
    pub(crate) fn test(
        &mut self,
        id: PatternId,
        tested: &Tested,
        fail: &mut Option<BlockId>,
    ) -> Lowered<()> {
        let source = self.source;
        let pattern = source.pattern(id);
        let (r#type, span) = (pattern.r#type, pattern.span);
        if r#type == TypeId::ERROR {
            return Err(Stop::Unsupported);
        }
        match &pattern.kind {
            PatternKind::Wild | PatternKind::Binding { sub: None, .. } => Ok(()),
            PatternKind::Binding { sub: Some(sub), .. } => self.test(*sub, tested, fail),
            PatternKind::Literal(literal) => {
                let literals = [literal.clone()];
                self.test_literals(&literals, r#type, tested, fail, span)
            }
            PatternKind::Range { start, end, kind } => {
                if let Some(start) = start {
                    let operator = BinaryOperatorKind::GreaterEq;
                    self.compare(operator, start, r#type, tested, fail, span);
                }
                if let Some(end) = end {
                    let operator = match kind {
                        RangeKind::Exclusive => BinaryOperatorKind::Lesser,
                        RangeKind::Inclusive => BinaryOperatorKind::LesserEQ,
                    };
                    self.compare(operator, end, r#type, tested, fail, span);
                }
                Ok(())
            }
            PatternKind::Or(patterns) => self.test_any(patterns, r#type, tested, fail, span),
            PatternKind::Variant {
                variant,
                name,
                fields,
            } => {
                self.test_variant(*variant, tested, fail, span);
                for (index, field) in fields.iter() {
                    let inside = tested.field(*variant, name, *index, self.owner(r#type));
                    self.test(*field, &inside, fail)?;
                }
                Ok(())
            }
            PatternKind::Error => Err(Stop::Failed),
        }
    }

    /// `a | b`: literals share one `switch`, other patterns are tried one after the other.
    fn test_any(
        &mut self,
        patterns: &[PatternId],
        r#type: TypeId,
        tested: &Tested,
        fail: &mut Option<BlockId>,
        span: Span,
    ) -> Lowered<()> {
        // names would have to be bound to one local whichever pattern takes the value
        if patterns.iter().any(|pattern| self.binds(*pattern)) {
            return Err(Stop::Unsupported);
        }
        let literals: Option<Vec<_>> = patterns
            .iter()
            .map(|pattern| match &self.source.pattern(*pattern).kind {
                PatternKind::Literal(literal) => Some(literal.clone()),
                _ => None,
            })
            .collect();
        if let Some(literals) = literals {
            return self.test_literals(&literals, r#type, tested, fail, span);
        }

        let Some((last, others)) = patterns.split_last() else {
            return Err(Stop::Unsupported);
        };
        let taken = self.body.alloc_block();
        for pattern in others {
            let mut next = None;
            self.test(*pattern, tested, &mut next)?;
            self.terminate(TerminatorKind::Goto(taken), span);
            // a pattern that takes everything leaves the rest of them untried
            let Some(next) = next else {
                self.block = taken;
                return Ok(());
            };
            self.block = next;
        }
        self.test(*last, tested, fail)?;
        self.terminate(TerminatorKind::Goto(taken), span);
        self.block = taken;
        Ok(())
    }

    fn binds(&self, id: PatternId) -> bool {
        match &self.source.pattern(id).kind {
            PatternKind::Binding { .. } => true,
            PatternKind::Or(patterns) => patterns.iter().any(|pattern| self.binds(*pattern)),
            PatternKind::Variant { fields, .. } => {
                fields.iter().any(|(_, field)| self.binds(*field))
            }
            _ => false,
        }
    }

    fn test_literals(
        &mut self,
        literals: &[Literal],
        r#type: TypeId,
        tested: &Tested,
        fail: &mut Option<BlockId>,
        span: Span,
    ) -> Lowered<()> {
        // comparing text is not built in
        let text = |literal: &Literal| matches!(literal, Literal::String(_) | Literal::Bytes(_));
        if literals.iter().any(text) {
            return Err(Stop::Unsupported);
        }
        let taken = self.body.alloc_block();
        let otherwise = *fail.get_or_insert_with(|| self.body.alloc_block());
        let cases = literals.iter().map(|literal| SwitchCase {
            value: literal.clone(),
            target: taken,
        });
        let kind = TerminatorKind::Switch {
            value: Operand::Copy(tested.place.clone()),
            r#type,
            cases: Arr::from_vec(cases.collect()),
            otherwise,
        };
        self.terminate(kind, span);
        self.block = taken;
        Ok(())
    }

    /// Goes on when the value is the variant `variant`, and to `fail` when not.
    pub(crate) fn test_variant(
        &mut self,
        variant: usize,
        tested: &Tested,
        fail: &mut Option<BlockId>,
        span: Span,
    ) {
        let u32 = self.mir.intern(Type::Primitive(InternalType::U32));
        let tag = Place::local(self.temporary(u32, span));
        self.assign(tag.clone(), Rvalue::Tag(tested.place.clone()), span);
        let taken = self.body.alloc_block();
        let otherwise = *fail.get_or_insert_with(|| self.body.alloc_block());
        let case = SwitchCase {
            value: Literal::Uint(variant as u128),
            target: taken,
        };
        let kind = TerminatorKind::Switch {
            value: Operand::Copy(tag),
            r#type: u32,
            cases: Arr::from_vec(vec![case]),
            otherwise,
        };
        self.terminate(kind, span);
        self.block = taken;
    }

    /// Goes on when `value operator bound` holds, and to `fail` when not.
    fn compare(
        &mut self,
        operator: BinaryOperatorKind,
        bound: &Literal,
        r#type: TypeId,
        tested: &Tested,
        fail: &mut Option<BlockId>,
        span: Span,
    ) {
        let bool = self.mir.intern(Type::Primitive(InternalType::Bool));
        let result = Place::local(self.temporary(bool, span));
        let comparison = Rvalue::Binary {
            operator,
            left: Operand::Copy(tested.place.clone()),
            right: self.literal(bound.clone(), r#type),
        };
        self.assign(result.clone(), comparison, span);
        let holds = self.body.alloc_block();
        let otherwise = *fail.get_or_insert_with(|| self.body.alloc_block());
        self.branch_on(Operand::Copy(result), holds, otherwise, span);
        self.block = holds;
    }

    /// The names, guard and body of an arm whose pattern took the value.
    fn arm(
        &mut self,
        arm: &Arm,
        tested: &Tested,
        destination: Option<Place>,
        fail: &mut Option<BlockId>,
    ) -> Lowered<()> {
        if let Some(guard) = arm.guard {
            // nothing is moved for a guard that may not hold
            self.bind(arm.pattern, tested, Binding::Guard)?;
            let span = self.checked(guard)?.span;
            let condition = self.operand(guard)?;
            let body = self.body.alloc_block();
            let otherwise = *fail.get_or_insert_with(|| self.body.alloc_block());
            self.branch_on(condition, body, otherwise, span);
            self.block = body;
            self.views.clear();
            self.bind(arm.pattern, tested, Binding::Moved)?;
        } else {
            self.bind(arm.pattern, tested, Binding::All)?;
        }
        self.lower(destination, arm.body)
    }

    /// Declares and fills the names of `id`. A name of a reference type borrows the value.
    pub(crate) fn bind(&mut self, id: PatternId, tested: &Tested, which: Binding) -> Lowered<()> {
        let source = self.source;
        let pattern = source.pattern(id);
        if let PatternKind::Variant {
            variant,
            name,
            fields,
        } = &pattern.kind
        {
            for (index, field) in fields.iter() {
                let owner = self.owner(pattern.r#type);
                self.bind(*field, &tested.field(*variant, name, *index, owner), which)?;
            }
            return Ok(());
        }
        let PatternKind::Binding { local, sub } = &pattern.kind else {
            return Ok(());
        };
        let r#type = source.local(*local).r#type;
        let value = match self.thir.types().get(r#type) {
            Type::Reference { mutable, .. } if r#type != pattern.r#type => Rvalue::Reference {
                mutable: *mutable,
                place: tested.place.clone(),
            },
            _ => Rvalue::Use(self.read(tested.place.clone(), r#type)),
        };
        let moves = matches!(value, Rvalue::Use(Operand::Move(_)));
        match which {
            Binding::Guard if moves => self.view(*local, pattern.r#type, tested, pattern.span),
            Binding::Moved if !moves => (),
            _ => {
                let declared = self.declare(*local)?;
                self.assign(Place::local(declared), value, pattern.span);
            }
        }
        match sub {
            Some(sub) => self.bind(*sub, tested, which),
            None => Ok(()),
        }
    }

    /// Makes `local` the matched part itself, seen through a `&`, so that nothing can be moved out of it.
    fn view(&mut self, local: thir::LocalId, r#type: TypeId, tested: &Tested, span: Span) {
        let reference = self.mir.intern(Type::Reference {
            mutable: Mutable::Immut,
            inner: r#type,
        });
        let borrowed = Place::local(self.temporary(reference, span));
        let value = Rvalue::Reference {
            mutable: Mutable::Immut,
            place: tested.place.clone(),
        };
        self.assign(borrowed.clone(), value, span);
        let mut view = borrowed;
        view.projections.push(Projection::Dereference);
        self.views.insert(local, view);
    }
}
