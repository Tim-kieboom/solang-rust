//! `match`, and the tests `is` and `?` make: the arms are tried in order, each one testing its pattern, binding its names and then
//! testing its guard. A value that no arm takes is unreachable: typeck checked that there is none.

use std::collections::BTreeSet;

use ast::{BinaryOperatorKind, Mutable, RangeKind};
use mir::{BlockId, Operand, Owner, Place, Projection, Rvalue, SwitchCase, TerminatorKind};
use thir::{Arm, ExpressionId, ExpressionKind, PatternId, PatternKind, Type, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory, vec_map::VecMapIndex},
    span::Span,
};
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
    /// each of them, into the locals that [`Builder::declare_alternatives`] made
    Declared,
}

/// The value the patterns of a `match` test, behind the references it is matched through.
pub(crate) struct Tested {
    pub(crate) place: Place,
}

/// What the field `index` of a tuple is called.
fn position_name(index: usize, span: Span) -> Ident {
    let mut names = SharedStrFactory::default();
    Ident::new(&mut names, &index.to_string(), span)
}

impl Tested {
    /// What the value, a reference, refers to.
    fn referred(&self) -> Self {
        let mut place = self.place.clone();
        place.projections.push(Projection::Dereference);
        Self { place }
    }

    /// The field at `index` of a value that is a tuple.
    fn part(&self, name: &Ident, index: usize) -> Self {
        let mut place = self.place.clone();
        place.projections.push(Projection::Field {
            index,
            name: name.clone(),
            owner: Owner::Plain,
        });
        Self { place }
    }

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
            // the names and the guard of the arm have a scope, which a test or guard that fails leaves too
            self.scopes.push(Vec::new());
            let shared = self.declare_alternatives(arm.pattern)?;
            // the alternative that is taken binds for good, before the guard says whether the arm is
            if arm.guard.is_some() && shared.iter().any(|local| self.moves(*local)) {
                return Err(Stop::Unsupported);
            }
            self.test(arm.pattern, &tested, &mut fail)?;
            let result = self.arm(arm, &tested, destination.clone(), &mut fail);
            let locals = self.scopes.pop().unwrap_or_default();
            if result.is_ok() {
                self.end_storage(&locals, span);
            }
            self.join(&mut join, result, span)?;
            match fail {
                Some(next) => {
                    self.block = next;
                    if arm.guard.is_some() || !shared.is_empty() {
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
            PatternKind::Tuple(parts) => {
                for (index, &part) in parts.iter().enumerate() {
                    let name = position_name(index, span);
                    let inside = tested.part(&name, index);
                    self.test(part, &inside, fail)?;
                }
                Ok(())
            }
            PatternKind::Deref(inner) => self.test(*inner, &tested.referred(), fail),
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
        // a name that only some alternatives bind would have no value after the others
        let names = patterns.first().map(|first| self.bound_names(*first));
        if patterns
            .iter()
            .any(|pattern| Some(self.bound_names(*pattern)) != names)
        {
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
            self.bind(*pattern, tested, Binding::Declared)?;
            self.terminate(TerminatorKind::Goto(taken), span);
            // a pattern that takes everything leaves the rest of them untried
            let Some(next) = next else {
                self.block = taken;
                return Ok(());
            };
            self.block = next;
        }
        self.test(*last, tested, fail)?;
        self.bind(*last, tested, Binding::Declared)?;
        self.terminate(TerminatorKind::Goto(taken), span);
        self.block = taken;
        Ok(())
    }

    /// The locals that `id` binds, in the order of their declarations.
    fn bound_names(&self, id: PatternId) -> BTreeSet<usize> {
        let mut names = BTreeSet::new();
        self.visit_bindings(id, false, &mut |local, _| {
            names.insert(local.index());
        });
        names
    }

    /// Calls `visit` for every name that `id` binds, and says whether it is below an or-pattern.
    fn visit_bindings(
        &self,
        id: PatternId,
        in_or: bool,
        visit: &mut impl FnMut(thir::LocalId, bool),
    ) {
        match &self.source.pattern(id).kind {
            PatternKind::Binding { local, sub } => {
                visit(*local, in_or);
                if let Some(sub) = sub {
                    self.visit_bindings(*sub, in_or, visit);
                }
            }
            // every alternative binds the same names
            PatternKind::Or(patterns) => {
                if let Some(first) = patterns.iter().next() {
                    self.visit_bindings(*first, true, visit);
                }
            }
            PatternKind::Variant { fields, .. } => {
                for (_, field) in fields.iter() {
                    self.visit_bindings(*field, in_or, visit);
                }
            }
            PatternKind::Tuple(parts) => {
                for &part in parts.iter() {
                    self.visit_bindings(part, in_or, visit);
                }
            }
            PatternKind::Deref(inner) => self.visit_bindings(*inner, in_or, visit),
            _ => {}
        }
    }

    /// Declares the names that an or-pattern inside `id` binds: each alternative writes them.
    pub(crate) fn declare_alternatives(&mut self, id: PatternId) -> Lowered<Vec<thir::LocalId>> {
        let mut shared = Vec::new();
        self.visit_bindings(id, false, &mut |local, in_or| {
            if in_or {
                shared.push(local);
            }
        });
        for &local in &shared {
            self.declare(local)?;
        }
        Ok(shared)
    }

    fn moves(&self, local: thir::LocalId) -> bool {
        self.source.is_moved(self.source.local(local).r#type)
    }

    fn test_literals(
        &mut self,
        literals: &[Literal],
        r#type: TypeId,
        tested: &Tested,
        fail: &mut Option<BlockId>,
        span: Span,
    ) -> Lowered<()> {
        let (value, r#type) = match literals.first() {
            Some(Literal::String(_)) => self.text(tested, r#type)?,
            Some(Literal::Bytes(_)) => return Err(Stop::Unsupported),
            _ => (tested.place.clone(), r#type),
        };
        let taken = self.body.alloc_block();
        let otherwise = *fail.get_or_insert_with(|| self.body.alloc_block());
        let cases = literals.iter().map(|literal| SwitchCase {
            value: literal.clone(),
            target: taken,
        });
        let kind = TerminatorKind::Switch {
            value: Operand::Copy(value),
            r#type,
            cases: Arr::from_vec(cases.collect()),
            otherwise,
        };
        self.terminate(kind, span);
        self.block = taken;
        Ok(())
    }

    /// What a `switch` on text reads: a `str` has no size, so the `&str` that points at it.
    fn text(&mut self, tested: &Tested, str: TypeId) -> Lowered<(Place, TypeId)> {
        let mut reference = tested.place.clone();
        if !matches!(reference.projections.pop(), Some(Projection::Dereference)) {
            return Err(Stop::Unsupported);
        }
        let r#type = self.mir.intern(Type::Reference {
            mutable: Mutable::Immut,
            inner: str,
        });
        Ok((reference, r#type))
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
        if let PatternKind::Deref(inner) = &pattern.kind {
            return self.bind(*inner, &tested.referred(), which);
        }
        if let PatternKind::Tuple(parts) = &pattern.kind {
            for (index, &part) in parts.iter().enumerate() {
                let name = position_name(index, pattern.span);
                self.bind(part, &tested.part(&name, index), which)?;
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
            Binding::Declared => {
                let place = self.local_place(*local)?;
                self.assign(place, value, pattern.span);
            }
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
