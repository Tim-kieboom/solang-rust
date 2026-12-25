//! Which places hold no value at each point of a body: a forward walk over its blocks, to a fixed point. A
//! place is moved where it is moved on any way there.

use std::collections::{BTreeMap, BTreeSet};

use faults::{FaultMode, Faultable};
use mir::{
    BlockId, Body, LocalId, Operand, Place, Projection, Rvalue, StatementKind, TerminatorKind,
};
use utils::{
    collections::vec_map::VecMapIndex,
    span::{Span, SpanLine},
};

use crate::{MoveFault, MoveFaultKind};

/// A step into a value that can be moved on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Field(usize),
    Variant(usize, usize),
}

/// A part of a local: all of it when there are no steps.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Path {
    local: usize,
    steps: Vec<Step>,
}

impl Path {
    /// The part of the local that `place` is in, and whether it goes on from there through a reference.
    fn of(place: &Place) -> (Self, bool) {
        let mut steps = Vec::new();
        for projection in &place.projections {
            steps.push(match projection {
                Projection::Field { index, .. } => Step::Field(*index),
                Projection::Variant { variant, index, .. } => Step::Variant(*variant, *index),
                Projection::Dereference => return (Self::new(place.local, steps), true),
            });
        }
        (Self::new(place.local, steps), false)
    }

    fn new(local: LocalId, steps: Vec<Step>) -> Self {
        Self {
            local: local.index(),
            steps,
        }
    }

    /// Whether `other` is this part or inside it.
    fn holds(&self, other: &Self) -> bool {
        self.local == other.local && other.steps.starts_with(&self.steps)
    }
}

type Moved = BTreeSet<Path>;

struct Walk<'a> {
    body: &'a Body,
    moved: Moved,
    /// empty while the fixed point is looked for
    faults: Option<Vec<MoveFault>>,
}

pub(crate) fn check(body: &Body) -> Vec<MoveFault> {
    let Some((entry, _)) = body.blocks().next() else {
        return Vec::new();
    };
    // what is moved where each block that is reached starts
    let mut starts: BTreeMap<usize, (BlockId, Moved)> =
        BTreeMap::from([(entry.index(), (entry, Moved::new()))]);
    let mut waiting = vec![entry];
    let mut walk = Walk {
        body,
        moved: Moved::new(),
        faults: None,
    };
    while let Some(block) = waiting.pop() {
        walk.moved = starts[&block.index()].1.clone();
        for next in walk.block(block) {
            let (_, start) = starts.entry(next.index()).or_insert_with(|| {
                waiting.push(next);
                (next, Moved::new())
            });
            let before = start.len();
            start.extend(walk.moved.iter().cloned());
            if start.len() != before {
                waiting.push(next);
            }
        }
    }

    walk.faults = Some(Vec::new());
    for (block, start) in starts.into_values() {
        walk.moved = start;
        walk.block(block);
    }
    walk.faults.unwrap_or_default()
}

impl Walk<'_> {
    /// Runs the block on what is moved, and gives where it goes on.
    fn block(&mut self, id: BlockId) -> Vec<BlockId> {
        let block = self.body.block(id);
        for statement in &block.statements {
            match &statement.kind {
                StatementKind::Assign { place, value } => {
                    self.rvalue(value, statement.span);
                    self.write(place, statement.span);
                }
                StatementKind::StorageLive(local) | StatementKind::StorageDead(local) => {
                    let all = Path::new(*local, Vec::new());
                    self.moved.retain(|path| !all.holds(path));
                }
            }
        }
        let Some(terminator) = &block.terminator else {
            return Vec::new();
        };
        let span = terminator.span;
        match &terminator.kind {
            TerminatorKind::Goto(target) => vec![*target],
            TerminatorKind::Switch {
                value,
                cases,
                otherwise,
                ..
            } => {
                self.operand(value, span);
                let targets = cases.iter().map(|case| case.target);
                targets.chain([*otherwise]).collect()
            }
            TerminatorKind::Call {
                arguments,
                destination,
                target,
                ..
            } => {
                for argument in arguments.iter() {
                    self.operand(argument, span);
                }
                self.write(destination, span);
                target.iter().copied().collect()
            }
            TerminatorKind::Assert {
                condition, target, ..
            } => {
                self.operand(condition, span);
                vec![*target]
            }
            TerminatorKind::Drop { target, .. } => vec![*target],
            TerminatorKind::Return | TerminatorKind::Resume | TerminatorKind::Unreachable => {
                Vec::new()
            }
        }
    }

    fn rvalue(&mut self, value: &Rvalue, span: Span) {
        match value {
            Rvalue::Use(operand)
            | Rvalue::Unary { operand, .. }
            | Rvalue::NegationOverflows(operand)
            | Rvalue::Length(operand)
            | Rvalue::Cast { operand, .. }
            | Rvalue::Unsize { operand, .. } => self.operand(operand, span),
            Rvalue::Binary { left, right, .. } | Rvalue::Overflows { left, right, .. } => {
                self.operand(left, span);
                self.operand(right, span);
            }
            Rvalue::Aggregate { fields, .. } | Rvalue::Variant { fields, .. } => {
                for field in fields.iter() {
                    self.operand(field, span);
                }
            }
            Rvalue::Reference { place, .. } | Rvalue::Tag(place) => self.read(place, span),
            Rvalue::SizeOf(_) => (),
        }
    }

    fn operand(&mut self, operand: &Operand, span: Span) {
        match operand {
            Operand::Copy(place) => self.read(place, span),
            Operand::Move(place) => {
                self.read(place, span);
                match Path::of(place) {
                    (path, false) => {
                        self.moved.insert(path);
                    }
                    (_, true) => self.fault(MoveFaultKind::MoveOutOfBorrow, span),
                }
            }
            Operand::Constant(_) => (),
        }
    }

    /// Reading needs the whole of the place to be there.
    fn read(&mut self, place: &Place, span: Span) {
        let (read, through) = Path::of(place);
        let gone = self
            .moved
            .iter()
            // of what is behind a reference, only the reference itself is read here
            .any(|path| path.holds(&read) || (!through && read.holds(path)));
        if gone {
            self.used_after_move(place.local, span);
        }
    }

    /// Writing brings a place back, unless what it is a part of is gone.
    fn write(&mut self, place: &Place, span: Span) {
        let (written, through) = Path::of(place);
        if through {
            self.read(place, span);
            return;
        }
        if self
            .moved
            .iter()
            .any(|path| *path != written && path.holds(&written))
        {
            self.used_after_move(place.local, span);
        }
        self.moved.retain(|path| !written.holds(path));
    }

    fn used_after_move(&mut self, local: LocalId, span: Span) {
        let name = self.body.local(local).name.as_ref();
        let name = name.map_or("a value", |name| name.as_str()).into();
        self.fault(MoveFaultKind::UseAfterMove { name }, span);
    }

    fn fault(&mut self, kind: MoveFaultKind, span: Span) {
        let Some(faults) = &mut self.faults else {
            return;
        };
        // one mistake can be read in steps: a pattern tests a value and then binds from it
        if !faults
            .iter()
            .any(|fault| fault.kind == kind && overlap(fault.span, span))
        {
            faults.push(MoveFault::new_fault(kind, span, FaultMode::Error));
        }
    }
}

fn overlap(left: Span, right: Span) -> bool {
    let at = |it: SpanLine| (it.line, it.offset);
    left == right
        || (left.path == right.path
            && at(left.start) < at(right.end)
            && at(right.start) < at(left.end))
}
