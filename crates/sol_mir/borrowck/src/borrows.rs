//! Borrow conflicts (GRAMMAR 3.1, the rules being Rust's): while a reference is still to be used, what it
//! borrows is not changed or moved, and beside a `&mut` nothing else reads it either. Three walks over a
//! body: which locals are used later, what each local borrows, and whether an access is at odds with a
//! borrow that is live where it is made.
//!
//! A borrow is followed inside one body. Through a call, the signature says what the result, and what is
//! behind a `&mut`, can borrow from each argument. So a reference does not outlive what it refers to: not a
//! local that ends, and what a parameter borrows goes only where the signature lets it.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use ast::{ArrayKind, Mutable};
use collect::DefId;
use faults::{FaultMode, Faultable};
use mir::{
    BlockId, Body, LocalId, Operand, Place, Projection, Rvalue, Statement, StatementKind,
    TerminatorKind, Unwind,
};
use thir::{Borrowing, Item, Signature, Sink, Thir, Type, TypeId, TypeTable};
use utils::{collections::vec_map::VecMapIndex, span::Span};

use crate::{MoveFault, MoveFaultKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Field(usize),
    Variant(usize, usize),
    Dereference,
}

/// A part of a local, or of what it refers to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Path {
    local: usize,
    parts: Vec<Part>,
}

impl Path {
    fn of(place: &Place) -> Self {
        let parts = place
            .projections
            .iter()
            .map(|projection| match projection {
                Projection::Field { index, .. } => Part::Field(*index),
                Projection::Variant { variant, index, .. } => Part::Variant(*variant, *index),
                Projection::Dereference => Part::Dereference,
            })
            .collect();
        Self {
            local: place.local.index(),
            parts,
        }
    }

    fn through_reference(&self) -> bool {
        self.parts.contains(&Part::Dereference)
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.local == other.local && self.parts.iter().zip(&other.parts).all(|(a, b)| a == b)
    }
}

#[derive(Debug)]
struct Loan {
    path: Path,
    mutable: Mutable,
    /// the temporary that holds the `&mut` of a method's `this` until the call: a two-phase borrow, which
    /// is like a `&` while nothing else holds it
    reserved_by: Option<usize>,
    /// set for what a parameter borrows of the caller's when the body starts
    origin: Option<(usize, Level)>,
}

/// Whether a parameter's borrow is that of the reference it is, or of what is inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Reference,
    Inner,
}

/// How a place is used.
#[derive(Clone, Copy)]
enum Access {
    Read,
    /// an assignment: what only is behind a reference that the place holds is not touched
    Write,
    /// a `&mut`
    Borrow,
    Move,
}

/// What each local borrows: the loans, by their number.
type Holds = BTreeMap<usize, BTreeSet<usize>>;

type Live = BTreeSet<usize>;

pub(crate) fn check<'a>(
    body: &'a Body,
    thir: &'a Thir,
    types: &'a TypeTable,
    signature_of: &'a dyn Fn(DefId) -> Option<&'a Signature>,
    own: Option<DefId>,
) -> Vec<MoveFault> {
    let Some((entry, _)) = body.blocks().next() else {
        return Vec::new();
    };
    let mut walk = Walk {
        body,
        thir,
        types,
        signature_of,
        borrowing: own
            .and_then(signature_of)
            .and_then(|signature| signature.borrowing.as_ref()),
        referents: BTreeMap::new(),
        locals: body
            .locals()
            .map(|(id, local)| (id.index(), (id, local.r#type)))
            .collect(),
        loans: Vec::new(),
        made_at: BTreeMap::new(),
        holds: Holds::new(),
        live: Live::new(),
        faults: Vec::new(),
        report: false,
    };
    let blocks: Vec<BlockId> = body.blocks().map(|(id, _)| id).collect();
    let live_in = walk.liveness(&blocks);

    let parameters = walk.parameters();
    let mut starts = BTreeMap::from([(entry.index(), (entry, parameters))]);
    let mut waiting = vec![entry];
    while let Some(block) = waiting.pop() {
        walk.holds = starts[&block.index()].1.clone();
        for (next, holds) in walk.block(block, &live_in) {
            let (_, into) = starts.entry(next.index()).or_insert_with(|| {
                waiting.push(next);
                (next, holds.clone())
            });
            let mut changed = false;
            for (local, loans) in holds {
                let held = into.entry(local).or_default();
                for loan in loans {
                    changed |= held.insert(loan);
                }
            }
            if changed {
                waiting.push(next);
            }
        }
    }

    walk.report = true;
    for (block, holds) in starts.into_values() {
        walk.holds = holds;
        walk.block(block, &live_in);
    }
    walk.faults
}

struct Walk<'a> {
    body: &'a Body,
    thir: &'a Thir,
    types: &'a TypeTable,
    signature_of: &'a dyn Fn(DefId) -> Option<&'a Signature>,
    /// what the signature of this body says; `None` for a body without one that can be read
    borrowing: Option<&'a Borrowing>,
    /// what stands for the caller's value behind each reference parameter, and the position of the parameter
    referents: BTreeMap<usize, usize>,
    locals: BTreeMap<usize, (LocalId, TypeId)>,
    loans: Vec<Loan>,
    /// the loan of each place in the code that makes one, so that walking it again makes the same
    made_at: BTreeMap<(usize, usize), usize>,
    holds: Holds,
    /// what is used after the statement that is being looked at
    live: Live,
    faults: Vec<MoveFault>,
    /// `false` while the fixed point is looked for
    report: bool,
}

/// Whether a value of this type can hold a reference. A type parameter can, where `parameters` says so.
/// `inside` are the structs and enums that have been looked into: one of them again adds nothing.
fn holds_reference(
    thir: &Thir,
    types: &TypeTable,
    r#type: TypeId,
    parameters: bool,
    inside: &mut HashSet<DefId>,
) -> bool {
    let part = |part: TypeId, inside: &mut HashSet<DefId>| {
        holds_reference(thir, types, part, parameters, inside)
    };
    match types.get(r#type) {
        Type::Reference { .. } => true,
        Type::Parameter { .. } | Type::Associated { .. } => parameters,
        Type::Pointer(inner) => part(*inner, inside),
        Type::Tuple(parts) => parts.iter().any(|&it| part(it, inside)),
        Type::Array { kind, element } => {
            matches!(kind, ArrayKind::RefSlice | ArrayKind::MutRefSlice) || part(*element, inside)
        }
        Type::Named { def, arguments } => {
            if arguments.iter().any(|&argument| part(argument, inside)) {
                return true;
            }
            if !inside.insert(*def) {
                return false;
            }
            // the fields are types of the table of the THIR, and a parameter is one of the arguments
            let mut field =
                |r#type: TypeId| holds_reference(thir, thir.types(), r#type, false, inside);
            // one that was looked into and held none is not looked into again: one that holds one ends the walk
            match thir.shape(*def) {
                Some(Item::Struct(structure)) => structure.fields.iter().any(|it| field(it.r#type)),
                Some(Item::Enum(enumeration)) => enumeration
                    .variants
                    .iter()
                    .flat_map(|variant| variant.fields.iter())
                    .any(|it| field(it.r#type)),
                _ => false,
            }
        }
        Type::Primitive(_) | Type::Dyn { .. } | Type::Error => false,
    }
}

impl Walk<'_> {
    fn type_of(&self, local: usize) -> Option<TypeId> {
        self.locals.get(&local).map(|&(_, r#type)| r#type)
    }

    fn can_borrow(&self, local: usize) -> bool {
        self.type_of(local).is_some_and(|r#type| {
            holds_reference(self.thir, self.types, r#type, true, &mut HashSet::new())
        })
    }

    /// What a local of type `&mut` refers to, when `operand` is a copy of one: copying it lends it.
    fn lent(&self, operand: &Operand) -> Option<Place> {
        let Operand::Copy(place) = operand else {
            return None;
        };
        if !place.projections.is_empty() {
            return None;
        }
        let r#type = self.type_of(place.local.index())?;
        let mutable = matches!(
            self.types.get(r#type),
            Type::Reference { mutable, .. } if mutable.is_mut()
        );
        mutable.then(|| {
            let mut lent = place.clone();
            lent.projections.push(Projection::Dereference);
            lent
        })
    }

    /// What the parameters borrow when the body starts. A reference parameter borrows the caller's value,
    /// which holds what the caller lent it.
    fn parameters(&mut self) -> Holds {
        let mut holds = Holds::new();
        let after_locals = self.locals.keys().next_back().map_or(0, |last| last + 1);
        for (position, parameter) in self.body.parameters().iter().enumerate() {
            let local = parameter.index();
            if !self.can_borrow(local) {
                continue;
            }
            let referent = after_locals + position;
            let reference = self.type_of(local).map(|r#type| self.types.get(r#type));
            let mutable = match reference {
                Some(&Type::Reference { mutable, .. }) => Some(mutable),
                _ => None,
            };
            // what a reference refers to brings borrows only if it can hold any
            let holds_inside = match reference {
                Some(&Type::Reference { inner, .. }) => {
                    holds_reference(self.thir, self.types, inner, true, &mut HashSet::new())
                }
                _ => true,
            };
            let mut origin = |level: Level, mutable: Mutable| {
                self.loans.push(Loan {
                    path: Path {
                        local: referent,
                        parts: Vec::new(),
                    },
                    mutable,
                    reserved_by: None,
                    origin: Some((position, level)),
                });
                self.loans.len() - 1
            };
            if let Some(mutable) = mutable {
                let outer = origin(Level::Reference, mutable);
                let inner = holds_inside.then(|| origin(Level::Inner, Mutable::Immut));
                self.referents.insert(referent, position);
                holds.insert(referent, inner.into_iter().collect());
                holds.insert(local, BTreeSet::from([outer]));
            } else {
                let inner = origin(Level::Inner, Mutable::Immut);
                holds.insert(referent, BTreeSet::from([inner]));
                holds.insert(local, BTreeSet::from([inner]));
            }
        }
        holds
    }

    /// What the values that `local` borrows borrow themselves.
    fn borrowed_inside(&self, local: usize) -> BTreeSet<usize> {
        let mut inside = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut waiting = vec![local];
        while let Some(local) = waiting.pop() {
            for loan in self.held(local) {
                let path = &self.loans[loan].path;
                match path.through_reference() {
                    true if seen.insert(path.local) => waiting.push(path.local),
                    true => (),
                    false => inside.extend(self.held(path.local)),
                }
            }
        }
        inside
    }

    /// The locals that are used from the start of each block on.
    fn liveness(&self, blocks: &[BlockId]) -> BTreeMap<usize, Live> {
        let mut live_in: BTreeMap<usize, Live> = BTreeMap::new();
        loop {
            let mut changed = false;
            for &block in blocks.iter().rev() {
                let live = self.live_before(block, &live_in).remove(0);
                if live_in.get(&block.index()) != Some(&live) {
                    live_in.insert(block.index(), live);
                    changed = true;
                }
            }
            if !changed {
                return live_in;
            }
        }
    }

    /// What is used from before each statement of the block on, then from before its terminator, and from
    /// its end.
    fn live_before(&self, id: BlockId, live_in: &BTreeMap<usize, Live>) -> Vec<Live> {
        let block = self.body.block(id);
        let of = |target: BlockId| live_in.get(&target.index()).cloned().unwrap_or_default();
        let mut end = Live::new();
        let mut live = Live::new();
        if let Some(terminator) = &block.terminator {
            let unwound = |unwind: Unwind| match unwind {
                Unwind::Continue => Live::new(),
                Unwind::Cleanup(target) => of(target),
            };
            match &terminator.kind {
                TerminatorKind::Goto(target) => end = of(*target),
                TerminatorKind::Switch {
                    cases, otherwise, ..
                } => {
                    end = of(*otherwise);
                    cases.iter().for_each(|case| end.extend(of(case.target)));
                }
                TerminatorKind::Call {
                    target,
                    destination,
                    unwind,
                    ..
                } => {
                    end = target.map(of).unwrap_or_default();
                    if destination.projections.is_empty() {
                        end.remove(&destination.local.index());
                    }
                    end.extend(unwound(*unwind));
                }
                TerminatorKind::Assert { target, unwind, .. }
                | TerminatorKind::Drop { target, unwind, .. } => {
                    end = of(*target);
                    end.extend(unwound(*unwind));
                }
                TerminatorKind::Return => {
                    end.insert(self.body.return_local().index());
                }
                TerminatorKind::Resume | TerminatorKind::Unreachable => (),
            }
            live = end.clone();
            match &terminator.kind {
                TerminatorKind::Switch { value, .. } => uses(value, &mut live),
                TerminatorKind::Call {
                    arguments,
                    destination,
                    ..
                } => {
                    if !destination.projections.is_empty() {
                        live.insert(destination.local.index());
                    }
                    arguments.iter().for_each(|it| uses(it, &mut live));
                }
                TerminatorKind::Assert { condition, .. } => uses(condition, &mut live),
                TerminatorKind::Drop { place, .. } => {
                    live.insert(place.local.index());
                }
                _ => (),
            }
        }
        let mut before = vec![live.clone(), end];
        for statement in block.statements.iter().rev() {
            match &statement.kind {
                StatementKind::Assign { place, value } => {
                    match place.projections.is_empty() {
                        true => live.remove(&place.local.index()),
                        false => live.insert(place.local.index()),
                    };
                    for_each_operand(value, |it| uses(it, &mut live));
                    if let Rvalue::Reference { place, .. } | Rvalue::Tag(place) = value {
                        live.insert(place.local.index());
                    }
                }
                StatementKind::StorageLive(local) | StatementKind::StorageDead(local) => {
                    live.remove(&local.index());
                }
                StatementKind::Forget(operand) => uses(operand, &mut live),
            }
            before.insert(0, live.clone());
        }
        before
    }

    /// Walks the block on what is borrowed, and gives where it goes on with what.
    fn block(&mut self, id: BlockId, live_in: &BTreeMap<usize, Live>) -> Vec<(BlockId, Holds)> {
        let live = self.live_before(id, live_in);
        let block = self.body.block(id);
        for (position, statement) in block.statements.iter().enumerate() {
            self.statement(
                (id.index(), position),
                statement,
                &live[position],
                &live[position + 1],
            );
        }
        let count = block.statements.len();
        let Some(terminator) = &block.terminator else {
            return Vec::new();
        };
        let (before, after) = (&live[count], &live[count + 1]);
        let span = terminator.span;
        let unwound = |unwind: Unwind, holds: &Holds| match unwind {
            Unwind::Continue => None,
            Unwind::Cleanup(target) => Some((target, holds.clone())),
        };
        let mut next = Vec::new();
        match &terminator.kind {
            TerminatorKind::Goto(target) => next.push((*target, self.holds.clone())),
            TerminatorKind::Switch {
                value,
                cases,
                otherwise,
                ..
            } => {
                self.live = before.clone();
                self.operand(value, span);
                let targets = cases.iter().map(|case| case.target).chain([*otherwise]);
                next.extend(targets.map(|target| (target, self.holds.clone())));
            }
            TerminatorKind::Call {
                function,
                arguments,
                destination,
                target,
                unwind,
            } => {
                self.live = before.clone();
                self.arguments(id, arguments, after, span);
                next.extend(unwound(*unwind, &self.holds));
                let given = self.given_back(function.function, arguments);
                self.required_static(function.function, arguments, span);
                self.live = after.clone();
                self.written(destination, given, span);
                self.stored(function.function, arguments);
                next.extend(target.map(|target| (target, self.holds.clone())));
            }
            TerminatorKind::Assert {
                condition,
                target,
                unwind,
                ..
            } => {
                self.live = before.clone();
                self.operand(condition, span);
                next.push((*target, self.holds.clone()));
                next.extend(unwound(*unwind, &self.holds));
            }
            TerminatorKind::Drop { target, unwind, .. } => {
                next.push((*target, self.holds.clone()));
                next.extend(unwound(*unwind, &self.holds));
            }
            TerminatorKind::Return => {
                if self.report {
                    self.returns(span);
                }
            }
            TerminatorKind::Resume | TerminatorKind::Unreachable => (),
        }
        next
    }

    fn statement(
        &mut self,
        at: (usize, usize),
        statement: &Statement,
        before: &Live,
        after: &Live,
    ) {
        let span = statement.span;
        self.live = before.clone();
        match &statement.kind {
            StatementKind::Assign { place, value } => {
                let loans = self.rvalue(at, place, value, span);
                self.live = after.clone();
                self.written(place, loans, statement.written);
            }
            StatementKind::StorageLive(local) => {
                self.holds.remove(&local.index());
                self.forget(local.index(), false);
            }
            StatementKind::StorageDead(local) => {
                self.holds.remove(&local.index());
                self.ends(local.index(), after, span);
                self.forget(local.index(), false);
            }
            StatementKind::Forget(operand) => self.operand(operand, span),
        }
    }

    /// Faults when `local` ends while what borrows it is still used.
    fn ends(&mut self, local: usize, after: &Live, span: Span) {
        let borrowed = self.holds.iter().any(|(holder, loans)| {
            (after.contains(holder) || self.referents.contains_key(holder))
                && loans.iter().any(|&loan| {
                    let path = &self.loans[loan].path;
                    path.local == local && !path.through_reference()
                })
        });
        if borrowed {
            let name = self.name_of(local);
            self.fault(MoveFaultKind::BorrowOutlivesValue { name }, span);
        }
    }

    /// What the source calls the local at `local`; temporaries have no name.
    fn name_of(&self, local: usize) -> Option<Box<str>> {
        let &(id, _) = self.locals.get(&local)?;
        let name = self.body.local(id).name.as_ref()?;
        Some(name.as_str().into())
    }

    /// Checks what leaves the body: the result, and what was put behind a `&mut` parameter.
    fn returns(&mut self, span: Span) {
        let result = self.held(self.body.return_local().index());
        self.leaves(&result, Sink::Result, span);
        let referents: Vec<_> = self.referents.clone().into_iter().collect();
        for (referent, position) in referents {
            let held = self.held(referent);
            self.leaves(&held, Sink::Argument(position), span);
        }
    }

    fn leaves(&mut self, loans: &BTreeSet<usize>, sink: Sink, span: Span) {
        for &loan in loans {
            let Loan { path, origin, .. } = &self.loans[loan];
            match *origin {
                Some((position, _)) if sink == Sink::Argument(position) => (),
                Some(origin) if !self.may_reach(origin, sink) => {
                    let name = self.name_of(path.local);
                    self.fault(MoveFaultKind::LifetimeMismatch { name }, span);
                }
                Some(_) => (),
                None if !path.through_reference() => {
                    let name = self.name_of(path.local);
                    self.fault(MoveFaultKind::BorrowOutlivesValue { name }, span);
                }
                None => (),
            }
        }
    }

    /// Whether the signature lets what a parameter borrows go to `sink`.
    fn may_reach(&self, (position, level): (usize, Level), sink: Sink) -> bool {
        let Some(argument) = self
            .borrowing
            .and_then(|borrowing| borrowing.arguments.get(position))
        else {
            return true;
        };
        let sinks = match level {
            Level::Reference => argument.reference.as_ref().unwrap_or(&argument.inner),
            Level::Inner => &argument.inner,
        };
        // what lives for the whole program may go anywhere
        sinks.contains(&sink) || sinks.contains(&Sink::Static)
    }

    /// Drops the loans of what `local` holds, or of what it refers to only.
    fn forget(&mut self, local: usize, only_behind: bool) {
        let loans = &self.loans;
        for held in self.holds.values_mut() {
            held.retain(|&loan| {
                let path = &loans[loan].path;
                path.local != local || (only_behind && !path.through_reference())
            });
        }
    }

    fn held(&self, local: usize) -> BTreeSet<usize> {
        self.holds.get(&local).cloned().unwrap_or_default()
    }

    /// Makes the `&` or `&mut` of `path`, and gives what the reference borrows.
    fn borrow(
        &mut self,
        at: (usize, usize),
        destination: &Place,
        mutable: Mutable,
        place: &Place,
        span: Span,
    ) -> BTreeSet<usize> {
        let path = Path::of(place);
        let two_phase = mutable.is_mut()
            && destination.projections.is_empty()
            && self.body.is_two_phase(destination.local);
        let access = match mutable.is_mut() && !two_phase {
            true => Access::Borrow,
            false => Access::Read,
        };
        let mut loans = self.reborrowed(mutable, place);
        self.access(&path, access, &loans, span);
        let loan = *self.made_at.entry(at).or_insert_with(|| {
            self.loans.push(Loan {
                path,
                mutable,
                reserved_by: two_phase.then(|| destination.local.index()),
                origin: None,
            });
            self.loans.len() - 1
        });
        loans.insert(loan);
        loans
    }

    /// What a new reference to `place` borrows besides the place itself. Through a `&` that is itself read
    /// from behind a reference, it is what that `&` borrows: the way to it does not have to last.
    fn reborrowed(&self, mutable: Mutable, place: &Place) -> BTreeSet<usize> {
        let local = place.local.index();
        let last = place
            .projections
            .iter()
            .rposition(|projection| matches!(projection, Projection::Dereference));
        let Some(reference) = last.map(|last| &place.projections[..last]) else {
            return self.held(local);
        };
        let behind = reference
            .iter()
            .any(|projection| matches!(projection, Projection::Dereference));
        match behind && !mutable.is_mut() && !self.is_mutable_reference(local, reference) {
            true => self.borrowed_inside(local),
            false => self.held(local),
        }
    }

    /// Whether the field that `projections` of `local` ends in is a `&mut`.
    fn is_mutable_reference(&self, local: usize, projections: &[Projection]) -> bool {
        let Some(mut r#type) = self.type_of(local) else {
            return false;
        };
        let mut types = self.types;
        for projection in projections {
            let found = match (types.get(r#type), projection) {
                (Type::Reference { inner, .. }, Projection::Dereference) => Some(*inner),
                (Type::Named { def, .. }, Projection::Field { index, .. }) => {
                    let Some(Item::Struct(structure)) = self.thir.shape(*def) else {
                        return false;
                    };
                    // the fields are types of the table of the THIR
                    types = self.thir.types();
                    structure.fields.get(*index).map(|field| field.r#type)
                }
                _ => None,
            };
            match found {
                Some(found) => r#type = found,
                None => return false,
            }
        }
        matches!(types.get(r#type), Type::Reference { mutable, .. } if mutable.is_mut())
    }

    fn value(
        &mut self,
        at: (usize, usize),
        destination: &Place,
        operand: &Operand,
        span: Span,
    ) -> BTreeSet<usize> {
        match self.lent(operand) {
            Some(lent) => self.borrow(at, destination, Mutable::Mut, &lent, span),
            None => {
                self.operand(operand, span);
                match operand {
                    // what is copied out of a reference borrows what the value behind it does
                    Operand::Copy(place) | Operand::Move(place)
                        if Path::of(place).through_reference() =>
                    {
                        self.borrowed_inside(place.local.index())
                    }
                    Operand::Copy(place) | Operand::Move(place) => self.held(place.local.index()),
                    Operand::Constant(_) => BTreeSet::new(),
                }
            }
        }
    }

    fn rvalue(
        &mut self,
        at: (usize, usize),
        destination: &Place,
        value: &Rvalue,
        span: Span,
    ) -> BTreeSet<usize> {
        match value {
            Rvalue::Reference { mutable, place } => {
                self.borrow(at, destination, *mutable, place, span)
            }
            Rvalue::Use(operand)
            | Rvalue::Cast { operand, .. }
            | Rvalue::Unsize { operand, .. } => self.value(at, destination, operand, span),
            Rvalue::Anchored { value, anchor } => {
                self.operand(value, span);
                self.value(at, destination, anchor, span)
            }
            Rvalue::Aggregate { fields, .. } | Rvalue::Variant { fields, .. } => {
                let mut loans = BTreeSet::new();
                for field in fields.iter() {
                    loans.extend(self.value(at, destination, field, span));
                }
                loans
            }
            Rvalue::Tag(place) => {
                self.access(&Path::of(place), Access::Read, &BTreeSet::new(), span);
                BTreeSet::new()
            }
            _ => {
                for_each_operand(value, |it| self.operand(it, span));
                BTreeSet::new()
            }
        }
    }

    fn operand(&mut self, operand: &Operand, span: Span) {
        let none = BTreeSet::new();
        match operand {
            Operand::Copy(place) => self.access(&Path::of(place), Access::Read, &none, span),
            Operand::Move(place) => self.access(&Path::of(place), Access::Move, &none, span),
            Operand::Constant(_) => (),
        }
    }

    /// The arguments are read, and then the `&mut`s among them start to be used. A reference that only was
    /// needed to read an argument is done with by then, as in `xs.push(xs[0])`.
    fn arguments(&mut self, block: BlockId, arguments: &[Operand], after: &Live, span: Span) {
        let body = self.body;
        let at = |position| body.argument_span(block, position).unwrap_or(span);
        for (position, argument) in arguments.iter().enumerate() {
            self.operand(argument, at(position));
        }
        self.live = after.clone();
        for argument in arguments {
            if let Operand::Copy(place) | Operand::Move(place) = argument
                && place.projections.is_empty()
            {
                self.live.insert(place.local.index());
            }
        }
        for (position, argument) in arguments.iter().enumerate() {
            let span = at(position);
            let (Operand::Copy(place) | Operand::Move(place)) = argument else {
                continue;
            };
            let local = place.local.index();
            let own = self.held(local);
            // a two-phase borrow is a `&mut` from here on
            for &loan in &own {
                if self.loans[loan].reserved_by == Some(local) {
                    let path = self.loans[loan].path.clone();
                    self.access(&path, Access::Borrow, &own, span);
                }
            }
            if let Some(lent) = self.lent(argument) {
                self.access(&Path::of(&lent), Access::Borrow, &own, span);
            }
        }
    }

    fn borrowing_of(&self, function: DefId) -> Option<&Borrowing> {
        (self.signature_of)(function)?.borrowing.as_ref()
    }

    /// What `argument` borrows.
    fn borrowed_by(&self, argument: &Operand) -> BTreeSet<usize> {
        let (Operand::Copy(place) | Operand::Move(place)) = argument else {
            return BTreeSet::new();
        };
        self.held(place.local.index())
    }

    /// What of the arguments of a call of `function` can end up in `sink`.
    fn flowing(&self, borrowing: &Borrowing, arguments: &[Operand], sink: Sink) -> BTreeSet<usize> {
        let mut loans = BTreeSet::new();
        for (argument, borrows) in arguments.iter().zip(&borrowing.arguments) {
            let (Operand::Copy(place) | Operand::Move(place)) = argument else {
                continue;
            };
            match &borrows.reference {
                Some(reference) if reference.contains(&sink) => {
                    loans.extend(self.borrowed_by(argument));
                }
                // only what the value behind the reference borrows can get there
                Some(_) if borrows.inner.contains(&sink) => {
                    loans.extend(self.borrowed_inside(place.local.index()));
                }
                None if borrows.inner.contains(&sink) => {
                    loans.extend(self.borrowed_by(argument));
                }
                _ => (),
            }
        }
        loans
    }

    /// What the result of a call of `function` borrows.
    fn given_back(&self, function: DefId, arguments: &[Operand]) -> BTreeSet<usize> {
        match self.borrowing_of(function) {
            Some(borrowing) => self.flowing(borrowing, arguments, Sink::Result),
            // without a signature to read, anything can come out of anything
            None => arguments
                .iter()
                .flat_map(|argument| self.borrowed_by(argument))
                .collect(),
        }
    }

    /// Faults when an argument that has to live for the whole program borrows what does not.
    fn required_static(&mut self, function: DefId, arguments: &[Operand], span: Span) {
        if !self.report {
            return;
        }
        let Some(borrowing) = self.borrowing_of(function) else {
            return;
        };
        let loans = self.flowing(borrowing, arguments, Sink::Static);
        for loan in loans {
            let Loan { path, origin, .. } = &self.loans[loan];
            match *origin {
                Some(origin) if !self.may_reach(origin, Sink::Static) => {
                    let name = self.name_of(path.local);
                    self.fault(MoveFaultKind::LifetimeMismatch { name }, span);
                }
                Some(_) => (),
                None if !path.through_reference() => {
                    let name = self.name_of(path.local);
                    self.fault(MoveFaultKind::BorrowOutlivesValue { name }, span);
                }
                None => (),
            }
        }
    }

    /// A call may put what one argument borrows where a `&mut` argument points.
    fn stored(&mut self, function: DefId, arguments: &[Operand]) {
        for (position, argument) in arguments.iter().enumerate() {
            let (Operand::Copy(place) | Operand::Move(place)) = argument else {
                continue;
            };
            let Some(r#type) = self.type_of(place.local.index()) else {
                continue;
            };
            let Type::Reference { mutable, inner } = self.types.get(r#type) else {
                continue;
            };
            let takes = mutable.is_mut()
                && holds_reference(self.thir, self.types, *inner, true, &mut HashSet::new());
            if !takes {
                continue;
            }
            let others = match self.borrowing_of(function) {
                Some(borrowing) => self.flowing(borrowing, arguments, Sink::Argument(position)),
                None => arguments
                    .iter()
                    .enumerate()
                    .filter(|(other, _)| *other != position)
                    .flat_map(|(_, argument)| self.borrowed_by(argument))
                    .collect(),
            };
            for loan in self.held(place.local.index()) {
                let target = self.loans[loan].path.local;
                self.holds.entry(target).or_default().extend(&others);
            }
        }
    }

    fn written(&mut self, place: &Place, mut loans: BTreeSet<usize>, span: Span) {
        let path = Path::of(place);
        self.access(&path, Access::Write, &BTreeSet::new(), span);
        let local = path.local;
        if path.parts.is_empty() {
            // what was borrowed through the local is another thing from here on
            self.forget(local, true);
            loans.retain(|&loan| {
                let path = &self.loans[loan].path;
                path.local != local || !path.through_reference()
            });
            self.holds.remove(&local);
        }
        if !self.can_borrow(local) {
            return;
        }
        if path.through_reference() {
            for loan in self.held(local) {
                let target = self.loans[loan].path.local;
                self.holds.entry(target).or_default().extend(&loans);
            }
        }
        self.holds.entry(local).or_default().extend(loans);
    }

    /// Faults when a live loan, other than those in `own`, does not allow `access` to `path`.
    fn access(&mut self, path: &Path, access: Access, own: &BTreeSet<usize>, span: Span) {
        if !self.report {
            return;
        }
        let at_odds = self.holds.iter().any(|(holder, loans)| {
            self.live.contains(holder)
                && loans.difference(own).any(|&number| {
                    let loan = &self.loans[number];
                    if !loan.path.overlaps(path) {
                        return false;
                    }
                    let reserved = loan.reserved_by.is_some_and(|temporary| {
                        self.holds
                            .iter()
                            .filter(|(other, held)| {
                                held.contains(&number) && self.live.contains(other)
                            })
                            .all(|(&other, _)| other == temporary)
                    });
                    match access {
                        Access::Read => loan.mutable.is_mut() && !reserved,
                        Access::Write => {
                            let behind = loan.path.parts.get(path.parts.len()..);
                            !behind.is_some_and(|rest| rest.contains(&Part::Dereference))
                        }
                        Access::Borrow | Access::Move => true,
                    }
                })
        });
        if !at_odds {
            return;
        }
        let name = self.name_of(path.local);
        let kind = match access {
            Access::Move => MoveFaultKind::MoveWhileBorrowed { name },
            _ => MoveFaultKind::BorrowConflict { name },
        };
        self.fault(kind, span);
    }

    fn fault(&mut self, kind: MoveFaultKind, span: Span) {
        if !self.report {
            return;
        }
        // one mistake can be read in steps
        if !self
            .faults
            .iter()
            .any(|fault| fault.span.start.line == span.start.line && fault.span.path == span.path)
        {
            self.faults
                .push(MoveFault::new_fault(kind, span, FaultMode::Error));
        }
    }
}

fn uses(operand: &Operand, live: &mut Live) {
    if let Operand::Copy(place) | Operand::Move(place) = operand {
        live.insert(place.local.index());
    }
}

fn for_each_operand(value: &Rvalue, mut each: impl FnMut(&Operand)) {
    match value {
        Rvalue::Use(operand)
        | Rvalue::Unary { operand, .. }
        | Rvalue::NegationOverflows(operand)
        | Rvalue::Length(operand)
        | Rvalue::Cast { operand, .. }
        | Rvalue::Unsize { operand, .. } => each(operand),
        Rvalue::Anchored {
            value: left,
            anchor: right,
        }
        | Rvalue::Binary { left, right, .. }
        | Rvalue::Overflows { left, right, .. } => {
            each(left);
            each(right);
        }
        Rvalue::Aggregate { fields, .. } | Rvalue::Variant { fields, .. } => {
            fields.iter().for_each(each);
        }
        Rvalue::Reference { .. } | Rvalue::Tag(_) | Rvalue::SizeOf(_) => (),
    }
}
