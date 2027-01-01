//! Borrow conflicts (GRAMMAR 3.1, the rules being Rust's): while a reference is still to be used, what it
//! borrows is not changed or moved, and beside a `&mut` nothing else reads it either. Three walks over a
//! body: which locals are used later, what each local borrows, and whether an access is at odds with a
//! borrow that is live where it is made.
//!
//! A borrow is followed inside one body. Through a call, the signature says what the result, and what is
//! behind a `&mut`, can borrow from each argument. So a reference does not outlive what it refers to: not a
//! local that ends, and what a parameter borrows goes only where the signature lets it.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use thir::Closure;

use ast::{ArrayKind, Mutable};
use collect::DefId;
use faults::Faultable;
use mir::{
    BlockId, Body, Callee, LocalId, Operand, Place, Projection, Rvalue, Statement, StatementKind,
    TerminatorKind, Unwind,
};
use thir::{Borrowing, Item, Sink, Thir, Type, TypeId, TypeTable};
use utils::{collections::vec_map::VecMapIndex, span::Span};

use crate::{MoveFault, MoveFaultKind, SignatureOf, captures::Captures, moves};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Field(usize),
    Variant(usize, usize),
    Dereference,
    /// into a `*T`, which is the local's own: it is not behind a reference
    Owned,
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
                Projection::Owned => Part::Owned,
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
    /// where it is made: that of a parameter is its name
    span: Span,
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

/// What each local borrows: the loans, by their number. Besides the locals, it has the entries of
/// [`lifetime_key`] and [`referent_key`], which no local is, so that they join where blocks do.
type Holds = BTreeMap<usize, BTreeSet<usize>>;

/// How many lifetimes of a type are told apart.
const LIFETIMES: usize = 8;

/// The entry for what `local`, of a type with several lifetimes, borrows by its lifetime at `position`.
fn lifetime_key(local: usize, position: usize) -> usize {
    usize::MAX / 2 + local * (LIFETIMES + 1) + position
}

/// The entry for the loan that made `local` a reference to a whole local.
fn referent_key(local: usize) -> usize {
    lifetime_key(local, LIFETIMES)
}

type Live = BTreeSet<usize>;

pub(crate) fn check<'a>(
    body: &'a Body,
    types: &'a TypeTable,
    captures: Captures<'a>,
    own: Option<DefId>,
) -> (Vec<MoveFault>, u64) {
    let (thir, signature_of) = (captures.thir, captures.signature_of);
    let Some((entry, _)) = body.blocks().next() else {
        return (Vec::new(), 0);
    };
    let mut walk = Walk {
        body,
        thir,
        types,
        signature_of,
        captures,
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
        at: (entry, 0),
        filled: BTreeMap::new(),
        visits: Cell::new(0),
    };
    let order = body.reverse_postorder();
    let live_in = walk.liveness(&order);

    let parameters = walk.parameters();
    let mut starts = BTreeMap::from([(entry.index(), (entry, parameters))]);
    // in reverse postorder, so that a block is walked again only for a loop
    let rank = moves::ranks(body, &order);
    let mut waiting = BTreeMap::from([(rank[entry.index()], entry)]);
    while let Some((_, block)) = waiting.pop_first() {
        walk.holds = starts[&block.index()].1.clone();
        for (next, holds) in walk.block(block, &live_in) {
            let (_, into) = starts.entry(next.index()).or_insert_with(|| {
                waiting.insert(rank[next.index()], next);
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
                waiting.insert(rank[next.index()], next);
            }
        }
    }

    walk.report = true;
    for (block, holds) in starts.into_values() {
        walk.holds = holds;
        walk.block(block, &live_in);
    }
    (walk.faults, walk.visits.get())
}

struct Walk<'a> {
    body: &'a Body,
    thir: &'a Thir,
    types: &'a TypeTable,
    signature_of: SignatureOf<'a>,
    /// what closures do with what they capture
    captures: Captures<'a>,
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
    /// the block and the statement that is being looked at, the count of them for the terminator
    at: (BlockId, usize),
    /// by loan: where it was last put into the result, or behind a reference
    filled: BTreeMap<usize, Span>,
    /// the statements and terminators that liveness and the walk looked at, each time it looked
    visits: Cell<u64>,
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
        Type::Parameter { .. } | Type::Associated { .. } | Type::Opaque { .. } => parameters,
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
                Some(Item::Struct(structure) | Item::Closure(Closure { structure, .. })) => {
                    structure.fields.iter().any(|it| field(it.r#type))
                }
                Some(Item::Enum(enumeration)) => enumeration
                    .variants
                    .iter()
                    .flat_map(|variant| variant.fields.iter())
                    .any(|it| field(it.r#type)),
                _ => false,
            }
        }
        Type::Counted { element, .. } => part(*element, inside),
        Type::Primitive(_)
        | Type::Limited { .. }
        | Type::Dyn { .. }
        | Type::Length(_)
        | Type::Error => false,
    }
}

/// Whether a `Cell` is reached through a value of `r#type`, which is then written through a `&`.
fn holds_cell(thir: &Thir, types: &TypeTable, r#type: TypeId, inside: &mut HashSet<DefId>) -> bool {
    let part = |part: TypeId, inside: &mut HashSet<DefId>| holds_cell(thir, types, part, inside);
    match types.get(r#type) {
        Type::Reference { inner, .. } | Type::Pointer(inner) => part(*inner, inside),
        Type::Tuple(parts) => parts.iter().any(|&it| part(it, inside)),
        Type::Array { element, .. } | Type::Counted { element, .. } => part(*element, inside),
        Type::Named { def, arguments } => {
            if Some(*def) == types.cell() || arguments.iter().any(|&it| part(it, inside)) {
                return true;
            }
            if !inside.insert(*def) {
                return false;
            }
            // the fields are types of the table of the THIR
            let mut field = |r#type: TypeId| holds_cell(thir, thir.types(), r#type, inside);
            match thir.shape(*def) {
                Some(Item::Struct(structure) | Item::Closure(Closure { structure, .. })) => {
                    structure.fields.iter().any(|it| field(it.r#type))
                }
                Some(Item::Enum(enumeration)) => enumeration
                    .variants
                    .iter()
                    .flat_map(|variant| variant.fields.iter())
                    .any(|it| field(it.r#type)),
                _ => false,
            }
        }
        // what it is, is not known here
        Type::Opaque { .. } => true,
        _ => false,
    }
}

/// Whether a value of `r#type`, of the table of the THIR, can hold a reference to a `to`.
fn refers_to(thir: &Thir, r#type: TypeId, to: TypeId, inside: &mut HashSet<DefId>) -> bool {
    let mut part = |part: TypeId| refers_to(thir, part, to, inside);
    match thir.types().get(r#type) {
        Type::Reference { inner, .. } | Type::Pointer(inner) => *inner == to || part(*inner),
        Type::Tuple(parts) => parts.iter().any(|&it| part(it)),
        Type::Array { element, .. } | Type::Counted { element, .. } => part(*element),
        Type::Named { def, arguments } => {
            if arguments.iter().any(|&it| part(it)) {
                return true;
            }
            if !inside.insert(*def) {
                return false;
            }
            let mut field = |r#type: TypeId| refers_to(thir, r#type, to, inside);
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
        _ => false,
    }
}

impl Walk<'_> {
    fn type_of(&self, local: usize) -> Option<TypeId> {
        self.locals.get(&local).map(|&(_, r#type)| r#type)
    }

    fn reaches_cell(&self, local: usize) -> bool {
        self.type_of(local)
            .is_some_and(|r#type| holds_cell(self.thir, self.types, r#type, &mut HashSet::new()))
    }

    fn can_borrow(&self, local: usize) -> bool {
        self.type_of(local).is_some_and(|r#type| {
            holds_reference(self.thir, self.types, r#type, true, &mut HashSet::new())
        })
    }

    /// The locals that a write through `reference` can put a borrow into. A reference also holds what the
    /// values it refers to borrow, which is no place to write to: only what it borrows mutably is, and only
    /// what can hold a reference. A local that came to hold a borrow of itself would not count it against
    /// itself, and the borrow would be lost.
    fn written_through(&self, reference: usize) -> Vec<usize> {
        // a `Cell` is written through a `&` too
        let through_cell = self.reaches_cell(reference);
        self.held(reference)
            .into_iter()
            .map(|loan| &self.loans[loan])
            // a guard of a `RefCell` borrows the cell by a `&`, and writes what is in it
            .filter(|loan| {
                through_cell || loan.mutable.is_mut() || self.reaches_cell(loan.path.local)
            })
            .map(|loan| loan.path.local)
            // what stands behind a parameter is no local, and takes anything
            .filter(|&local| self.type_of(local).is_none() || self.can_borrow(local))
            .collect()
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
            let span = self.body.local(*parameter).span;
            let mut origin = |level: Level, mutable: Mutable| {
                self.loans.push(Loan {
                    span,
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
                // what is put in a `Cell` behind it leaves the body as through a `&mut`
                if self.reaches_cell(local) {
                    self.referents.insert(referent, position);
                }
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

    /// The locals that are used from the start of each block on; `order` is the reverse postorder of the body.
    fn liveness(&self, order: &[BlockId]) -> BTreeMap<usize, Live> {
        // in postorder, each block after those it goes on to, except along a loop: a body without a loop
        // settles in one round, which a second one shows; a block that is not reached comes last
        let mut blocks: Vec<BlockId> = order.iter().rev().copied().collect();
        let mut reached = vec![false; self.body.block_bound()];
        blocks
            .iter()
            .for_each(|block| reached[block.index()] = true);
        let unreached = self.body.blocks().map(|(id, _)| id);
        let unreached: Vec<_> = unreached.filter(|id| !reached[id.index()]).collect();
        blocks.extend(unreached.into_iter().rev());
        let mut live_in: BTreeMap<usize, Live> = BTreeMap::new();
        loop {
            let mut changed = false;
            for &block in &blocks {
                let live = self.live_before(block, &live_in).swap_remove(0);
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
        self.visits
            .set(self.visits.get() + block.statements.len() as u64 + 1);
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
        // from the end back, turned around at the end
        let mut before = vec![end, live.clone()];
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
            before.push(live.clone());
        }
        before.reverse();
        before
    }

    /// Walks the block on what is borrowed, and gives where it goes on with what.
    fn block(&mut self, id: BlockId, live_in: &BTreeMap<usize, Live>) -> Vec<(BlockId, Holds)> {
        let live = self.live_before(id, live_in);
        let block = self.body.block(id);
        for (position, statement) in block.statements.iter().enumerate() {
            self.at = (id, position);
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
        self.at = (id, count);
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
                // what a closure gives back or keeps is never borrowed from the closure itself, only from what
                // the closure borrows
                let lending = match function.callee {
                    Callee::Named | Callee::Shim => &arguments[..],
                    Callee::Value(_) => &arguments[arguments.len().min(1)..],
                };
                let mut given = self.given_back(function.function, lending);
                if let Callee::Value(kind) = function.callee
                    && let Some(Operand::Copy(closure) | Operand::Move(closure)) = arguments.first()
                {
                    let local = closure.local.index();
                    given.extend(match kind {
                        // handed over, so what it holds goes where it went
                        thir::CallKind::FnOnce => self.held(local),
                        thir::CallKind::Fn | thir::CallKind::FnMut => self.borrowed_inside(local),
                    });
                }
                self.required_static(function.function, arguments, span);
                let lifetimes = match destination.projections.is_empty() {
                    true => self.given_back_by_lifetime(function.function, lending),
                    false => Vec::new(),
                };
                self.live = after.clone();
                self.written(destination, given, span);
                self.set_lifetimes(destination.local.index(), lifetimes);
                self.stored(function.function, lending);
                // a call of a closure names no function, but has the type of what is called
                if let Callee::Value(kind) = function.callee
                    && let Some(&callee) = function.generics.first()
                    && let Type::Named { def, .. } = self.types.get(callee)
                {
                    self.stored_by_call(*def, kind, arguments);
                }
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
                if let Rvalue::Aggregate { r#struct, fields } = value {
                    self.stored_by_closure(*r#struct, fields);
                }
                let lifetimes = self.lifetimes_moved(place, value);
                self.written(place, loans, statement.written);
                self.set_lifetimes(place.local.index(), lifetimes);
                if let Rvalue::Reference {
                    place: referred, ..
                } = value
                {
                    self.set_referent(at, place, referred);
                }
            }
            StatementKind::StorageLive(local) => {
                self.holds.remove(&local.index());
                self.forget_lifetimes(local.index());
                self.forget(local.index(), false);
            }
            StatementKind::StorageDead(local) => {
                self.holds.remove(&local.index());
                self.forget_lifetimes(local.index());
                self.ends(local.index(), after, span);
                self.forget(local.index(), false);
            }
            StatementKind::Forget(operand) => self.operand(operand, span),
        }
    }

    /// Faults when `local` ends while what borrows it is still used.
    fn ends(&mut self, local: usize, after: &Live, span: Span) {
        if !self.report {
            return;
        }
        let borrowed = self.holds.iter().find_map(|(&holder, loans)| {
            if !after.contains(&holder) && !self.referents.contains_key(&holder) {
                return None;
            }
            let loan = loans.iter().find(|&&loan| {
                let path = &self.loans[loan].path;
                path.local == local && !path.through_reference()
            })?;
            Some((holder, *loan))
        });
        let Some((holder, loan)) = borrowed else {
            return;
        };
        let sink = match self.referents.get(&holder) {
            Some(&position) => Some(Sink::Argument(position)),
            None => (holder == self.body.return_local().index()).then_some(Sink::Result),
        };
        let mut fault = self.outlived(loan, sink, span);
        if sink.is_none()
            && let Some(used) = self.next_use(holder, fault.span)
        {
            fault = fault.with_label(used, "the borrow is used later here");
        }
        self.report(fault);
    }

    /// `BorrowOutlivesValue` of `loan`, whose value ends at `end`, or with the body when it leaves it for
    /// `sink`.
    fn outlived(&self, loan: usize, sink: Option<Sink>, end: Span) -> MoveFault {
        let Loan { path, span, .. } = &self.loans[loan];
        let (local, borrowed) = (path.local, *span);
        let name = self.name_of(local);
        let ends = match &name {
            Some(name) => format!("`{name}` ends here, while it is still borrowed"),
            None => "the value ends here, while it is still borrowed".to_owned(),
        };
        let kind = MoveFaultKind::BorrowOutlivesValue { name };
        let mut fault = MoveFault::new_error(kind, borrowed).with_primary("borrowed here");
        let Some(sink) = sink else {
            return fault.with_label(crate::closing(end), ends);
        };
        if let Some((asks, _)) = self.asked(sink) {
            let kept = match sink {
                Sink::Argument(position) => self.body.parameters().get(position),
                Sink::Result | Sink::Static => None,
            };
            let kept = match kept.and_then(|&it| self.name_of(it.index())) {
                Some(name) => format!("what is behind `{name}`"),
                None => "the result".to_owned(),
            };
            fault = fault.with_label(asks, format!("{kept} is used after the function ends"));
        }
        let body = self.body.local(self.body.return_local()).span;
        if body.start.line != body.end.line {
            fault = fault.with_label(crate::closing(body), ends);
        }
        match self.filled.get(&loan) {
            Some(&left) if !holds(left, borrowed) => {
                fault.with_label(left, "it leaves the function here")
            }
            _ => fault,
        }
    }

    /// Where the signature says how long what goes to `sink` has to live, and what it says there.
    fn asked(&self, sink: Sink) -> Option<(Span, String)> {
        match sink {
            Sink::Result => {
                let said = "the result has to live as long as this says".to_owned();
                Some((self.body.result_written()?, said))
            }
            Sink::Argument(position) => {
                let parameter = self.body.local(*self.body.parameters().get(position)?);
                let name = parameter.name.as_ref()?.as_str();
                let said = format!("what is put behind `{name}` has to live as long as it says");
                Some((parameter.span, said))
            }
            Sink::Static => None,
        }
    }

    /// `LifetimeMismatch` at `span`: the parameter at `position` does not let what it borrows go to `sink`.
    fn mismatch(&self, position: usize, sink: Sink, span: Span) -> MoveFault {
        let parameter = self.body.parameters().get(position);
        let parameter = parameter.map(|&it| self.body.local(it));
        let name: Option<Box<str>> = parameter
            .and_then(|it| it.name.as_ref())
            .map(|name| name.as_str().into());
        let comes = parameter.zip(name.as_deref()).map(|(parameter, name)| {
            let said = format!("what `{name}` borrows comes in here");
            (parameter.span, said)
        });
        let kind = MoveFaultKind::LifetimeMismatch { name };
        let mut fault = MoveFault::new_error(kind, span);
        if let Some((from, said)) = comes {
            fault = fault.with_label(from, said);
        }
        match self.asked(sink) {
            Some((asks, said)) => fault.with_label(asks, said),
            None => fault,
        }
    }

    /// Where `holder` is used next after what is being looked at, on the way that gets there first; what it
    /// is given anew does not count. A use at `fault` itself is no later one.
    fn next_use(&self, holder: usize, fault: Span) -> Option<Span> {
        let (block, from) = self.at;
        let mut waiting = VecDeque::from([(block, from)]);
        let mut seen = BTreeSet::new();
        while let Some((id, from)) = waiting.pop_front() {
            let block = self.body.block(id);
            let mut killed = false;
            for statement in block.statements.iter().skip(from) {
                if reads(statement, holder) && statement.span != fault {
                    return Some(statement.span);
                }
                if overwrites(statement, holder) {
                    killed = true;
                    break;
                }
            }
            let Some(terminator) = block.terminator.as_ref().filter(|_| !killed) else {
                continue;
            };
            let holds = |operand: &Operand| {
                matches!(operand, Operand::Copy(place) | Operand::Move(place)
                    if place.local.index() == holder)
            };
            let mut next = Vec::new();
            match &terminator.kind {
                TerminatorKind::Goto(target) => next.push(*target),
                TerminatorKind::Switch {
                    value,
                    cases,
                    otherwise,
                    ..
                } => {
                    if holds(value) && terminator.span != fault {
                        return Some(terminator.span);
                    }
                    next.extend(cases.iter().map(|case| case.target).chain([*otherwise]));
                }
                TerminatorKind::Call {
                    arguments,
                    destination,
                    target,
                    ..
                } => {
                    let used = arguments.iter().enumerate().find_map(|(position, it)| {
                        let span = self.body.argument_span(id, position);
                        let span = span.unwrap_or(terminator.span);
                        (holds(it) && span != fault).then_some(span)
                    });
                    if used.is_some() {
                        return used;
                    }
                    let anew = destination.projections.is_empty();
                    if !(anew && destination.local.index() == holder) {
                        next.extend(*target);
                    }
                }
                TerminatorKind::Assert {
                    condition, target, ..
                } => {
                    if holds(condition) && terminator.span != fault {
                        return Some(terminator.span);
                    }
                    next.push(*target);
                }
                TerminatorKind::Drop { place, target, .. } => {
                    if place.local.index() == holder {
                        return Some(crate::closing(terminator.span));
                    }
                    next.push(*target);
                }
                TerminatorKind::Return | TerminatorKind::Resume | TerminatorKind::Unreachable => (),
            }
            for target in next {
                if seen.insert(target.index()) {
                    waiting.push_back((target, 0));
                }
            }
        }
        None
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
            let fault = match *origin {
                Some((position, _)) if sink == Sink::Argument(position) => continue,
                Some(origin) if !self.may_reach(origin, sink) => {
                    let at = self.filled.get(&loan).copied().unwrap_or(span);
                    let said = match sink {
                        Sink::Result => "returned here",
                        _ => "put there here",
                    };
                    self.mismatch(origin.0, sink, at).with_primary(said)
                }
                None if !path.through_reference() => self.outlived(loan, Some(sink), span),
                Some(_) | None => continue,
            };
            self.report(fault);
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

    /// What `value` borrows by lifetime, when it is a whole local that has that and `place` takes all of it.
    fn lifetimes_moved(&self, place: &Place, value: &Rvalue) -> Vec<BTreeSet<usize>> {
        let Rvalue::Use(Operand::Copy(from) | Operand::Move(from)) = value else {
            return Vec::new();
        };
        if !place.projections.is_empty() || !from.projections.is_empty() {
            return Vec::new();
        }
        (0..LIFETIMES)
            .map_while(|position| self.holds.get(&lifetime_key(from.local.index(), position)))
            .cloned()
            .collect()
    }

    fn set_lifetimes(&mut self, local: usize, lifetimes: Vec<BTreeSet<usize>>) {
        for (position, loans) in lifetimes.into_iter().take(LIFETIMES).enumerate() {
            self.holds.insert(lifetime_key(local, position), loans);
        }
    }

    /// Drops what is known by lifetime: `local` then borrows all it holds by each of them.
    fn forget_lifetimes(&mut self, local: usize) {
        for position in 0..=LIFETIMES {
            self.holds.remove(&lifetime_key(local, position));
        }
    }

    fn set_referent(&mut self, at: (usize, usize), destination: &Place, referred: &Place) {
        if destination.projections.is_empty()
            && referred.projections.is_empty()
            && let Some(&loan) = self.made_at.get(&at)
        {
            let key = referent_key(destination.local.index());
            self.holds.insert(key, BTreeSet::from([loan]));
        }
    }

    /// The local that `reference` refers to as a whole, when there is just one.
    fn referent(&self, reference: usize) -> Option<usize> {
        let mut locals = self
            .holds
            .get(&referent_key(reference))?
            .iter()
            .map(|&loan| self.loans[loan].path.local);
        let first = locals.next()?;
        locals.all(|local| local == first).then_some(first)
    }

    /// What `local` borrows by the lifetimes that `wanted` has, which is all of it where they are not told
    /// apart. `None` then.
    fn by_lifetimes(&self, local: usize, wanted: &[bool]) -> Option<BTreeSet<usize>> {
        let all = self.held(local);
        let mut told = BTreeSet::new();
        let mut selected = BTreeSet::new();
        for (position, &wanted) in wanted.iter().enumerate() {
            let loans = self.holds.get(&lifetime_key(local, position))?;
            told.extend(loans);
            if wanted {
                selected.extend(loans.intersection(&all).copied());
            }
        }
        // a loan that got in some other way is of an unknown lifetime
        all.is_subset(&told).then_some(selected)
    }

    /// What of the lifetimes of the value that `local` refers to reaches the result: what those borrow, and
    /// what the values borrow that they borrow.
    fn inside_by_lifetimes(&self, local: usize, wanted: &[bool]) -> Option<BTreeSet<usize>> {
        if wanted.is_empty() {
            return None;
        }
        let selected = self.by_lifetimes(self.referent(local)?, wanted)?;
        let mut inside = selected.clone();
        for loan in selected {
            let path = &self.loans[loan].path;
            match path.through_reference() {
                true => inside.extend(self.borrowed_inside(path.local)),
                false => inside.extend(self.held(path.local)),
            }
        }
        Some(inside)
    }

    /// What the result of a call of `function` borrows by each of its lifetimes.
    fn given_back_by_lifetime(
        &self,
        function: DefId,
        arguments: &[Operand],
    ) -> Vec<BTreeSet<usize>> {
        let Some(borrowing) = self.borrowing_of(function) else {
            return Vec::new();
        };
        borrowing
            .result_lifetimes
            .iter()
            .map(|sources| {
                let mut loans = BTreeSet::new();
                for ((argument, borrows), from) in arguments
                    .iter()
                    .zip(&borrowing.arguments)
                    .zip(sources.iter())
                {
                    let (Operand::Copy(place) | Operand::Move(place)) = argument else {
                        continue;
                    };
                    if from.reference {
                        loans.extend(self.borrowed_by(argument));
                    } else if from.inner && borrows.reference.is_some() {
                        loans.extend(self.borrowed_inside(place.local.index()));
                    } else if from.inner {
                        loans.extend(self.borrowed_by(argument));
                    }
                }
                loans
            })
            .collect()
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
                span,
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
        self.place_type(local, projections)
            .is_some_and(|(types, r#type)| {
                matches!(types.get(r#type), Type::Reference { mutable, .. } if mutable.is_mut())
            })
    }

    /// Whether the value at `place` can hold a reference; one whose type is not found here may.
    fn may_hold_reference(&self, place: &Place) -> bool {
        self.place_type(place.local.index(), &place.projections)
            .is_none_or(|(types, r#type)| {
                holds_reference(self.thir, types, r#type, true, &mut HashSet::new())
            })
    }

    /// The type that `projections` of `local` end in, with the table it is in.
    fn place_type(&self, local: usize, projections: &[Projection]) -> Option<(&TypeTable, TypeId)> {
        let mut r#type = self.type_of(local)?;
        let mut types = self.types;
        for projection in projections {
            r#type = match (types.get(r#type), projection) {
                (Type::Reference { inner, .. }, Projection::Dereference)
                | (Type::Pointer(inner), Projection::Owned) => *inner,
                (Type::Named { def, .. }, Projection::Field { index, .. }) => {
                    let Some(Item::Struct(structure) | Item::Closure(Closure { structure, .. })) =
                        self.thir.shape(*def)
                    else {
                        return None;
                    };
                    // the fields are types of the table of the THIR
                    types = self.thir.types();
                    structure.fields.get(*index)?.r#type
                }
                _ => return None,
            };
        }
        Some((types, r#type))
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
                    // plain data, such as a number read through `this`, takes no borrow with it
                    Operand::Copy(place) if !self.may_hold_reference(place) => BTreeSet::new(),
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
            | Rvalue::Unsize { operand, .. }
            | Rvalue::ArraySlice { operand, .. } => self.value(at, destination, operand, span),
            Rvalue::Anchored { value, anchor } => {
                self.operand(value, span);
                self.value(at, destination, anchor, span)
            }
            Rvalue::Aggregate { fields, .. }
            | Rvalue::Variant { fields, .. }
            | Rvalue::Array(fields)
            | Rvalue::Tuple(fields) => {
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
                    let local = place.local.index();
                    let told = (sink == Sink::Result)
                        .then(|| self.inside_by_lifetimes(local, &borrows.lifetimes))
                        .flatten();
                    loans.extend(told.unwrap_or_else(|| self.borrowed_inside(local)));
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
            let Loan {
                path,
                origin,
                span: borrowed,
                ..
            } = &self.loans[loan];
            let needs = "this needs it for the whole program";
            let fault = match *origin {
                Some(origin) if !self.may_reach(origin, Sink::Static) => self
                    .mismatch(origin.0, Sink::Static, span)
                    .with_primary(needs),
                None if !path.through_reference() => {
                    let name = self.name_of(path.local);
                    let kind = MoveFaultKind::BorrowOutlivesValue { name };
                    MoveFault::new_error(kind, *borrowed)
                        .with_primary("borrowed here")
                        .with_label(span, needs)
                }
                Some(_) | None => continue,
            };
            self.report(fault);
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
            let takes = (mutable.is_mut()
                || holds_cell(self.thir, self.types, *inner, &mut HashSet::new()))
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
            for target in self.written_through(place.local.index()) {
                if !others.is_empty() {
                    self.forget_lifetimes(target);
                }
                self.holds.entry(target).or_default().extend(&others);
            }
        }
    }

    /// A closure that is made puts what it borrows by one capture into what it borrows by another.
    fn stored_by_closure(&mut self, closure: DefId, fields: &[Operand]) {
        let Some(targets) = self.captures.stored_into(closure) else {
            return;
        };
        let Some(Item::Closure(Closure { structure, .. })) = self.thir.shape(closure) else {
            return;
        };
        let local_of = |operand: &Operand| match operand {
            Operand::Copy(place) | Operand::Move(place) => Some(place.local.index()),
            Operand::Constant(_) => None,
        };
        let types = self.thir.types();
        for position in targets {
            let (Some(field), Some(local)) = (
                structure.fields.get(position),
                fields.get(position).and_then(local_of),
            ) else {
                continue;
            };
            let Type::Reference { mutable, inner } = types.get(field.r#type) else {
                continue;
            };
            let takes = (mutable.is_mut()
                || holds_cell(self.thir, types, *inner, &mut HashSet::new()))
                && holds_reference(self.thir, types, *inner, true, &mut HashSet::new());
            if !takes {
                continue;
            }
            let mut others = BTreeSet::new();
            for (other, operand) in fields.iter().enumerate() {
                let Some(from) = local_of(operand).filter(|_| other != position) else {
                    continue;
                };
                // a reference that is captured gives what it holds, and itself only where that fits
                let captured = structure.fields.get(other).map(|it| types.get(it.r#type));
                let itself = match captured {
                    Some(&Type::Reference { inner: source, .. })
                        if matches!(types.get(source), Type::Reference { .. }) =>
                    {
                        refers_to(self.thir, *inner, source, &mut HashSet::new())
                    }
                    _ => true,
                };
                match itself {
                    true => others.extend(self.held(from)),
                    false => others.extend(self.borrowed_inside(from)),
                }
            }
            if others.is_empty() {
                continue;
            }
            for target in self.written_through(local) {
                self.forget_lifetimes(target);
                self.holds.entry(target).or_default().extend(&others);
            }
        }
    }

    /// A call of a closure may put what an argument borrows into what the closure borrows to change.
    fn stored_by_call(&mut self, closure: DefId, kind: thir::CallKind, arguments: &[Operand]) {
        if self
            .captures
            .stored_into(closure)
            .is_none_or(|it| it.is_empty())
        {
            return;
        }
        let Some((Operand::Copy(this) | Operand::Move(this), given)) = arguments.split_first()
        else {
            return;
        };
        let borrowed: BTreeSet<usize> = given
            .iter()
            .flat_map(|argument| self.borrowed_by(argument))
            .collect();
        if borrowed.is_empty() {
            return;
        }
        let closure = match kind {
            thir::CallKind::FnOnce => self.held(this.local.index()),
            thir::CallKind::Fn | thir::CallKind::FnMut => self.borrowed_inside(this.local.index()),
        };
        let targets: Vec<_> = closure
            .into_iter()
            .map(|loan| &self.loans[loan])
            .filter(|loan| loan.mutable.is_mut() || self.reaches_cell(loan.path.local))
            .map(|loan| loan.path.local)
            .filter(|&local| {
                self.type_of(local).is_some_and(|r#type| {
                    holds_reference(self.thir, self.types, r#type, true, &mut HashSet::new())
                })
            })
            .collect();
        for target in targets {
            self.forget_lifetimes(target);
            self.holds.entry(target).or_default().extend(&borrowed);
        }
    }

    fn written(&mut self, place: &Place, mut loans: BTreeSet<usize>, span: Span) {
        let path = Path::of(place);
        self.access(&path, Access::Write, &BTreeSet::new(), span);
        let local = path.local;
        // what is put into a part of a value, or through it, is of a lifetime that is not known here
        self.forget_lifetimes(local);
        if local == self.body.return_local().index() || path.through_reference() {
            self.filled.extend(loans.iter().map(|&loan| (loan, span)));
        }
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
            for target in self.written_through(local) {
                self.forget_lifetimes(target);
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
        let at_odds = self.holds.iter().find_map(|(&holder, loans)| {
            if !self.live.contains(&holder) {
                return None;
            }
            let found = loans.difference(own).find(|&&number| {
                let loan = &self.loans[number];
                if !loan.path.overlaps(path) {
                    return false;
                }
                let reserved = loan.reserved_by.is_some_and(|temporary| {
                    self.holds
                        .iter()
                        .filter(|(other, held)| held.contains(&number) && self.live.contains(other))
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
            });
            Some((holder, *found?))
        });
        let Some((holder, number)) = at_odds else {
            return;
        };
        let name = self.name_of(path.local);
        let kind = match access {
            Access::Move => MoveFaultKind::MoveWhileBorrowed { name },
            _ => MoveFaultKind::BorrowConflict { name },
        };
        let done = match access {
            Access::Read => "used here",
            Access::Write => "changed here",
            Access::Borrow => "borrowed mutably here",
            Access::Move => "moved here",
        };
        let fault = MoveFault::new_error(kind, span).with_primary(done);
        let fault = self.story(fault, holder, number);
        self.report(fault);
    }

    /// `fault` with where the borrow `number` starts and where `holder` uses it later.
    fn story(&self, mut fault: MoveFault, holder: usize, number: usize) -> MoveFault {
        let loan = &self.loans[number];
        let borrowed = match (loan.origin, loan.mutable.is_mut()) {
            (Some(_), _) => "borrowed by the caller, through this parameter",
            _ if loan.span == fault.span => "borrowed here, in an earlier turn of the loop",
            (None, true) => "borrowed mutably here",
            (None, false) => "borrowed here",
        };
        fault = fault.with_label(loan.span, borrowed);
        match self.next_use(holder, fault.span) {
            Some(used) => fault.with_label(used, "the borrow is used later here"),
            None => fault,
        }
    }

    /// Keeps `fault`, unless there is one on its line: one mistake can be read in steps.
    fn report(&mut self, fault: MoveFault) {
        if !self.report {
            return;
        }
        let at = fault.span;
        if !self
            .faults
            .iter()
            .any(|other| other.span.start.line == at.start.line && other.span.path == at.path)
        {
            self.faults.push(fault);
        }
    }
}

/// Whether `outer` is around `inner`, or is it.
fn holds(outer: Span, inner: Span) -> bool {
    let at = |line: utils::span::SpanLine| (line.line, line.offset);
    outer.path == inner.path && at(outer.start) <= at(inner.start) && at(inner.end) <= at(outer.end)
}

/// Whether `statement` uses what `local` holds.
fn reads(statement: &Statement, local: usize) -> bool {
    let mut found = false;
    match &statement.kind {
        StatementKind::Assign { place, value } => {
            for_each_operand(value, |it| {
                found |= matches!(it, Operand::Copy(place) | Operand::Move(place)
                    if place.local.index() == local);
            });
            if let Rvalue::Reference { place, .. } | Rvalue::Tag(place) = value {
                found |= place.local.index() == local;
            }
            // writing into a part of it, or through it, needs it
            found |= !place.projections.is_empty() && place.local.index() == local;
        }
        StatementKind::Forget(Operand::Copy(place) | Operand::Move(place)) => {
            found = place.local.index() == local;
        }
        _ => (),
    }
    found
}

fn overwrites(statement: &Statement, local: usize) -> bool {
    match &statement.kind {
        StatementKind::Assign { place, .. } => {
            place.projections.is_empty() && place.local.index() == local
        }
        StatementKind::StorageLive(it) | StatementKind::StorageDead(it) => it.index() == local,
        StatementKind::Forget(_) => false,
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
        | Rvalue::Unsize { operand, .. }
        | Rvalue::ArraySlice { operand, .. } => each(operand),
        Rvalue::Anchored {
            value: left,
            anchor: right,
        }
        | Rvalue::Binary { left, right, .. }
        | Rvalue::Overflows { left, right, .. } => {
            each(left);
            each(right);
        }
        Rvalue::Aggregate { fields, .. }
        | Rvalue::Variant { fields, .. }
        | Rvalue::Array(fields)
        | Rvalue::Tuple(fields) => {
            fields.iter().for_each(each);
        }
        Rvalue::Reference { .. } | Rvalue::Tag(_) | Rvalue::SizeOf(_) => (),
    }
}
