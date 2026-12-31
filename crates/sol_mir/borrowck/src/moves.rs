//! Which places hold no value at each point of a body: a forward walk over its blocks, to a fixed point. A
//! place is moved where it is moved on any way there, empty where it holds nothing on some way, and gone where
//! it holds nothing on every way. A local that was not written yet is empty and gone, but not moved: a name
//! that `is` binds is read only where it was written, which the walk does not follow.

use std::collections::HashSet;
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use faults::{Faultable, Fix};
use mir::{
    BlockId, Body, Callee, LocalId, Operand, Owner, Place, Projection, Rvalue, StatementKind, Step,
    TerminatorKind, Unwind,
};
use thir::TypeId;
use utils::{
    collections::vec_map::VecMapIndex,
    span::{Span, SpanLine},
};

use crate::{MoveFault, MoveFaultKind};

/// A part of a local: all of it when there are no steps.
/// Ordered by local and then by steps, so that the parts inside a part come right after it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Path {
    pub(crate) local: LocalId,
    pub(crate) steps: Vec<Step>,
}

impl Path {
    /// The part of the local that `place` is in, and whether it goes on from there through a reference.
    pub(crate) fn of(place: &Place) -> (Self, bool) {
        let mut steps = Vec::new();
        for projection in &place.projections {
            steps.push(match projection {
                Projection::Field { index, .. } => Step::Field(*index),
                Projection::Variant { variant, index, .. } => Step::Variant(*variant, *index),
                Projection::Dereference | Projection::Owned => {
                    return (Self::new(place.local, steps), true);
                }
            });
        }
        (Self::new(place.local, steps), false)
    }

    pub(crate) fn new(local: LocalId, steps: Vec<Step>) -> Self {
        Self { local, steps }
    }

    /// Whether `other` is this part or inside it.
    pub(crate) fn holds(&self, other: &Self) -> bool {
        self.local == other.local && other.steps.starts_with(&self.steps)
    }
}

/// What holds no value somewhere in a body.
#[derive(Debug, Clone, Default)]
pub(crate) struct State {
    /// moved on some way here
    pub(crate) moved: BTreeSet<Path>,
    /// holding nothing on some way here: moved, or not written yet
    pub(crate) empty: BTreeSet<Path>,
    /// holding nothing on every way here
    pub(crate) gone: BTreeSet<Path>,
    /// where each moved place was moved, for the fault of using it again
    moved_at: Vec<(Path, Span)>,
}

impl State {
    /// Before anything has run, only the parameters hold a value.
    fn at_entry(body: &Body) -> Self {
        let unwritten: BTreeSet<_> = body
            .locals()
            .map(|(id, _)| id)
            .filter(|id| !body.parameters().contains(id))
            .map(|id| Path::new(id, Vec::new()))
            .collect();
        Self {
            moved: BTreeSet::new(),
            empty: unwritten.clone(),
            gone: unwritten,
            moved_at: Vec::new(),
        }
    }

    /// Whether every way here leaves all of `path` empty.
    pub(crate) fn is_gone(&self, path: &Path) -> bool {
        covers(&self.gone, path)
    }

    fn take(&mut self, path: Path, span: Span) {
        self.moved_at.retain(|(it, _)| *it != path);
        self.moved_at.push((path.clone(), span));
        self.moved.insert(path.clone());
        self.clear(path);
    }

    /// Leaves `path` with nothing in it, without its having been moved.
    fn clear(&mut self, path: Path) {
        self.empty.insert(path.clone());
        self.gone.insert(path);
    }

    fn fill(&mut self, path: &Path) {
        remove_inside(&mut self.moved, path);
        remove_inside(&mut self.empty, path);
        remove_inside(&mut self.gone, path);
        self.moved_at.retain(|(it, _)| !path.holds(it));
    }

    /// Adds what another way here leaves, and says whether that changed anything.
    fn join(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for path in &other.moved {
            if !self.moved.contains(path) {
                changed |= self.moved.insert(path.clone());
            }
        }
        for (path, span) in &other.moved_at {
            if !self.moved_at.iter().any(|(it, _)| it == path) {
                self.moved_at.push((path.clone(), *span));
            }
        }
        for path in &other.empty {
            if !self.empty.contains(path) {
                changed |= self.empty.insert(path.clone());
            }
        }
        let both: BTreeSet<_> = self
            .gone
            .iter()
            .filter(|path| covers(&other.gone, path))
            .chain(other.gone.iter().filter(|path| covers(&self.gone, path)))
            .cloned()
            .collect();
        changed |= both != self.gone;
        self.gone = both;
        changed
    }
}

/// Whether `path` is one of `paths` or inside one.
fn covers(paths: &BTreeSet<Path>, path: &Path) -> bool {
    // those of its local that are not after it: the ones that hold it are among them
    let first = Path::new(path.local, Vec::new());
    paths.range(first..=path.clone()).any(|it| it.holds(path))
}

/// Takes `path` and what is inside it out of `paths`.
fn remove_inside(paths: &mut BTreeSet<Path>, path: &Path) {
    let inside: Vec<_> = paths
        .range(path.clone()..)
        .take_while(|it| path.holds(it))
        .cloned()
        .collect();
    for it in &inside {
        paths.remove(it);
    }
}

/// Where `body` calls a value by handing it over.
fn called_at(body: &Body) -> HashSet<(usize, usize)> {
    body.blocks()
        .filter_map(|(id, block)| {
            let terminator = block.terminator.as_ref()?;
            let TerminatorKind::Call { function, .. } = &terminator.kind else {
                return None;
            };
            let once = function.callee == Callee::Value(thir::CallKind::FnOnce);
            let span = body.argument_span(id, 0).unwrap_or(terminator.span);
            once.then_some((span.start.line, span.start.offset))
        })
        .collect()
}

struct Walk<'a> {
    body: &'a Body,
    /// where the calls are that use up a closure
    called: HashSet<(usize, usize)>,
    /// whether the operand that is looked at is such a closure
    calling: bool,
    state: State,
    /// empty while the fixed point is looked for
    faults: Option<Vec<MoveFault>>,
    type_name: &'a dyn Fn(TypeId) -> String,
}

/// What a walk that reports nothing is given: it names no types.
fn no_names(_: TypeId) -> String {
    String::new()
}

/// Where a block goes on. A panic goes on with what was moved before the call wrote its result.
struct Successors {
    targets: Vec<BlockId>,
    unwind: Option<(BlockId, State)>,
}

impl Successors {
    fn to(targets: Vec<BlockId>) -> Self {
        Self {
            targets,
            unwind: None,
        }
    }
}

/// What holds no value where each block that is reached starts.
pub(crate) fn starts(body: &Body) -> BTreeMap<usize, (BlockId, State)> {
    let Some((entry, _)) = body.blocks().next() else {
        return BTreeMap::new();
    };
    let mut starts = BTreeMap::from([(entry.index(), (entry, State::at_entry(body)))]);
    // the block that was made first goes next, which is near to the order they run: fewer are walked again
    let mut waiting = BTreeMap::from([(entry.index(), entry)]);
    let mut walk = Walk {
        body,
        called: HashSet::new(),
        calling: false,
        state: State::default(),
        faults: None,
        type_name: &no_names,
    };
    while let Some((_, block)) = waiting.pop_first() {
        walk.state = starts[&block.index()].1.clone();
        let Successors { targets, unwind } = walk.block(block);
        let after = walk.state.clone();
        for (next, state) in targets
            .into_iter()
            .map(|next| (next, after.clone()))
            .chain(unwind)
        {
            walk.state = state;
            match starts.entry(next.index()) {
                Entry::Vacant(free) => {
                    free.insert((next, walk.state.clone()));
                    waiting.insert(next.index(), next);
                }
                Entry::Occupied(mut taken) => {
                    if taken.get_mut().1.join(&walk.state) {
                        waiting.insert(next.index(), next);
                    }
                }
            }
        }
    }
    starts
}

/// What holds no value where the block `block`, which starts in `state`, ends.
pub(crate) fn at_end(body: &Body, block: BlockId, state: State) -> State {
    let mut walk = Walk {
        body,
        called: HashSet::new(),
        calling: false,
        state,
        faults: None,
        type_name: &no_names,
    };
    walk.statements(block);
    walk.state
}

pub(crate) fn check(body: &Body, type_name: &dyn Fn(TypeId) -> String) -> Vec<MoveFault> {
    let mut walk = Walk {
        type_name,
        body,
        called: called_at(body),
        calling: false,
        state: State::default(),
        faults: Some(Vec::new()),
    };
    for (block, start) in starts(body).into_values() {
        walk.state = start;
        walk.block(block);
    }
    walk.faults.unwrap_or_default()
}

impl Walk<'_> {
    fn statements(&mut self, id: BlockId) {
        for statement in &self.body.block(id).statements {
            match &statement.kind {
                StatementKind::Assign { place, value } => {
                    self.rvalue(value, statement.span);
                    self.write(place, statement.written);
                }
                StatementKind::StorageLive(local) | StatementKind::StorageDead(local) => {
                    let all = Path::new(*local, Vec::new());
                    self.state.fill(&all);
                    self.state.clear(all);
                }
                StatementKind::Forget(operand) => self.operand(operand, statement.span),
            }
        }
    }

    /// Runs the block on what is moved, and gives where it goes on.
    fn block(&mut self, id: BlockId) -> Successors {
        self.statements(id);
        let block = self.body.block(id);
        let Some(terminator) = &block.terminator else {
            return Successors::to(Vec::new());
        };
        let span = terminator.span;
        match &terminator.kind {
            TerminatorKind::Goto(target) => Successors::to(vec![*target]),
            TerminatorKind::Switch {
                value,
                cases,
                otherwise,
                ..
            } => {
                self.operand(value, span);
                let targets = cases.iter().map(|case| case.target);
                Successors::to(targets.chain([*otherwise]).collect())
            }
            TerminatorKind::Call {
                function,
                arguments,
                destination,
                target,
                unwind,
            } => {
                for (position, argument) in arguments.iter().enumerate() {
                    let written = self.body.argument_span(id, position);
                    // the first argument of a call of a value is the closure
                    self.calling =
                        position == 0 && function.callee == Callee::Value(thir::CallKind::FnOnce);
                    self.operand(argument, written.unwrap_or(span));
                    self.calling = false;
                }
                let unwind = self.unwound(*unwind);
                self.write(destination, span);
                Successors {
                    targets: target.iter().copied().collect(),
                    unwind,
                }
            }
            TerminatorKind::Assert {
                condition,
                target,
                unwind,
                ..
            } => {
                self.operand(condition, span);
                Successors {
                    targets: vec![*target],
                    unwind: self.unwound(*unwind),
                }
            }
            TerminatorKind::Drop {
                place,
                target,
                unwind,
                ..
            } => {
                if let (path, false) = Path::of(place) {
                    self.state.clear(path);
                }
                Successors {
                    targets: vec![*target],
                    unwind: self.unwound(*unwind),
                }
            }
            TerminatorKind::Return | TerminatorKind::Resume | TerminatorKind::Unreachable => {
                Successors::to(Vec::new())
            }
        }
    }

    fn unwound(&self, unwind: Unwind) -> Option<(BlockId, State)> {
        match unwind {
            Unwind::Continue => None,
            Unwind::Cleanup(block) => Some((block, self.state.clone())),
        }
    }

    fn rvalue(&mut self, value: &Rvalue, span: Span) {
        match value {
            Rvalue::Use(operand)
            | Rvalue::Unary { operand, .. }
            | Rvalue::NegationOverflows(operand)
            | Rvalue::Length(operand)
            | Rvalue::Cast { operand, .. }
            | Rvalue::Unsize { operand, .. }
            | Rvalue::ArraySlice { operand, .. } => self.operand(operand, span),
            Rvalue::Anchored {
                value: left,
                anchor: right,
            }
            | Rvalue::Binary { left, right, .. }
            | Rvalue::Overflows { left, right, .. } => {
                self.operand(left, span);
                self.operand(right, span);
            }
            Rvalue::Aggregate { fields, .. }
            | Rvalue::Variant { fields, .. }
            | Rvalue::Array(fields)
            | Rvalue::Tuple(fields) => {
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
                    (_, false) if owned(place) => {
                        let name = self.name_of(place.local);
                        self.fault(MoveFaultKind::MoveOutOfDrop { name }, span)
                    }
                    (path, false) => self.state.take(path, span),
                    (_, true) => {
                        let name = self.name_of(place.local);
                        self.fault(MoveFaultKind::MoveOutOfBorrow { name }, span)
                    }
                }
            }
            Operand::Constant(_) => (),
        }
    }

    /// Reading needs the whole of the place to be there.
    fn read(&mut self, place: &Place, span: Span) {
        let (read, through) = Path::of(place);
        let gone = self
            .state
            .moved
            .iter()
            // of what is behind a reference, only the reference itself is read here
            .any(|path| path.holds(&read) || (!through && read.holds(path)));
        if gone {
            self.used_after_move(&read, span);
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
            .state
            .moved
            .iter()
            .any(|path| *path != written && path.holds(&written))
        {
            self.used_after_move(&written, span);
        }
        self.state.fill(&written);
    }

    /// `UseAfterMove` of `used`, with where it was moved and why that did not copy it.
    fn used_after_move(&mut self, used: &Path, span: Span) {
        let name = self.name_of(used.local);
        let shown = name.as_deref().map(|name| format!("`{name}`"));
        let shown = shown.as_deref().unwrap_or("a value");
        let moved = self
            .state
            .moved_at
            .iter()
            .find(|(path, _)| path.holds(used) || used.holds(path));
        let note = moved.map(|(path, _)| match path.steps.is_empty() {
            true => {
                let r#type = (self.type_name)(self.body.local(path.local).r#type);
                format!("{shown} is moved, not copied: `{type}` is not `AutoCopy`")
            }
            false => format!("the part of {shown} is moved, not copied, not being `AutoCopy`"),
        });
        let again = self.calling
            && moved.is_some_and(|&(_, moved)| {
                self.called
                    .contains(&(moved.start.line, moved.start.offset))
            });
        let kind = match again {
            true => MoveFaultKind::CalledTwice { name },
            false => MoveFaultKind::UseAfterMove { name },
        };
        let mut fault = MoveFault::new_error(kind, span);
        if let Some(&(_, moved)) = moved {
            fault = match moved == span {
                true => fault.with_primary("moved here, in an earlier turn of the loop"),
                false => {
                    let label = format!("{shown} is moved here");
                    let fault = fault.with_primary("used here").with_label(moved, label);
                    match self.is_name_of(moved, used.local) {
                        true => fault.with_fix(Fix::after(moved, ".copy", "copy it there")),
                        false => fault,
                    }
                }
            };
        }
        if let Some(note) = note {
            fault = fault.with_note(note);
        }
        self.report(fault);
    }

    /// Whether `span` is as long as the name of `local`: what was moved there is the name alone, which
    /// something can be written after.
    fn is_name_of(&self, span: Span, local: LocalId) -> bool {
        self.body.local(local).name.as_ref().is_some_and(|name| {
            span.start.line == span.end.line
                && span.end.offset - span.start.offset == name.as_str().chars().count()
        })
    }

    /// What the source calls `local`; temporaries have no name.
    fn name_of(&self, local: LocalId) -> Option<Box<str>> {
        let name = self.body.local(local).name.as_ref()?;
        Some(name.as_str().into())
    }

    fn fault(&mut self, kind: MoveFaultKind, span: Span) {
        self.report(MoveFault::new_error(kind, span));
    }

    fn report(&mut self, fault: MoveFault) {
        let Some(faults) = &mut self.faults else {
            return;
        };
        // one mistake can be read in steps: a pattern tests a value and then binds from it
        if !faults
            .iter()
            .any(|other| other.kind == fault.kind && overlap(other.span, fault.span))
        {
            faults.push(fault);
        }
    }
}

/// Whether `place` goes into a value that has `Drop`, before any reference.
fn owned(place: &Place) -> bool {
    place
        .projections
        .iter()
        .take_while(|projection| !matches!(projection, Projection::Dereference | Projection::Owned))
        .any(|projection| {
            matches!(
                projection,
                Projection::Field {
                    owner: Owner::Drop,
                    ..
                } | Projection::Variant {
                    owner: Owner::Drop,
                    ..
                }
            )
        })
}

fn overlap(left: Span, right: Span) -> bool {
    let at = |it: SpanLine| (it.line, it.offset);
    left == right
        || (left.path == right.path
            && at(left.start) < at(right.end)
            && at(right.start) < at(left.end))
}
