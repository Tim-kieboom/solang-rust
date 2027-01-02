//! Which places hold no value at each point of a body: a forward walk over its blocks, to a fixed point. A
//! place is moved where it is moved on any way there, empty where it holds nothing on some way, and gone where
//! it holds nothing on every way. A local that was not written yet is empty and gone, but not moved: a name
//! that `is` binds is read only where it was written, which the walk does not follow.

use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::collections::{HashMap, HashSet};
use std::ops::Bound;
use std::rc::Rc;

use faults::{Faultable, Fix};
use mir::{
    BasicBlock, BlockId, Body, Callee, LocalId, Operand, Owner, Place, Projection, Rvalue,
    StatementKind, Step, TerminatorKind, Unwind,
};
use thir::TypeId;
use utils::{
    collections::vec_map::VecMapIndex,
    span::{Span, SpanLine},
};

use crate::{MoveCounts, MoveFault, MoveFaultKind, drops};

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
                Projection::Owned => Step::Owned,
                Projection::Dereference => {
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

/// What holds no value somewhere in a body, by local. A local that is not in it holds nothing and was not
/// moved, as before it is written and after its storage ends: most of a body's locals, most of the time, so
/// that what is carried from block to block is what is in use. The parts of a local are shared between the
/// states that have them the same, and copied where one is changed.
#[derive(Debug, Clone, Default)]
pub(crate) struct State {
    locals: BTreeMap<LocalId, Rc<Parts>>,
}

/// What holds no value in one local, by the steps into it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Parts {
    /// moved on some way here
    moved: BTreeSet<Vec<Step>>,
    /// holding nothing on some way here: moved, or not written yet
    empty: BTreeSet<Vec<Step>>,
    /// holding nothing on every way here
    gone: BTreeSet<Vec<Step>>,
    /// where each moved part was moved, for the fault of using it again
    moved_at: Vec<(Vec<Step>, Span)>,
}

impl Parts {
    /// Those of a local that was not written: all of it is empty and gone, and nothing was moved.
    fn unwritten() -> Self {
        Self {
            moved: BTreeSet::new(),
            empty: BTreeSet::from([Vec::new()]),
            gone: BTreeSet::from([Vec::new()]),
            moved_at: Vec::new(),
        }
    }

    /// Those of a local that holds all of its value.
    fn filled() -> Self {
        Self {
            moved: BTreeSet::new(),
            empty: BTreeSet::new(),
            gone: BTreeSet::new(),
            moved_at: Vec::new(),
        }
    }

    fn is_unwritten(&self) -> bool {
        *self == Self::unwritten()
    }

    /// The local, and the paths into it.
    fn size(&self) -> u64 {
        (1 + self.moved.len() + self.empty.len() + self.gone.len()) as u64
    }

    /// Adds what another way here leaves, and says whether that changed anything.
    fn join(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for steps in &other.moved {
            if !self.moved.contains(steps) {
                changed |= self.moved.insert(steps.clone());
            }
        }
        for (steps, span) in &other.moved_at {
            if !self.moved_at.iter().any(|(it, _)| it == steps) {
                self.moved_at.push((steps.clone(), *span));
            }
        }
        for steps in &other.empty {
            if !self.empty.contains(steps) {
                changed |= self.empty.insert(steps.clone());
            }
        }
        let both: BTreeSet<_> = self
            .gone
            .iter()
            .filter(|steps| covers(&other.gone, steps))
            .chain(other.gone.iter().filter(|steps| covers(&self.gone, steps)))
            .cloned()
            .collect();
        changed |= both != self.gone;
        self.gone = both;
        changed
    }
}

impl State {
    /// Before anything has run, only the parameters hold a value.
    fn at_entry(body: &Body) -> Self {
        let locals = body
            .parameters()
            .iter()
            .map(|&id| (id, Rc::new(Parts::filled())));
        Self {
            locals: locals.collect(),
        }
    }

    /// How many locals and paths it holds: what carrying it into a block costs.
    fn size(&self) -> u64 {
        self.locals.values().map(|parts| parts.size()).sum()
    }

    /// Whether every way here leaves all of `path` empty.
    pub(crate) fn is_gone(&self, path: &Path) -> bool {
        self.locals
            .get(&path.local)
            .is_none_or(|parts| covers(&parts.gone, &path.steps))
    }

    /// The parts of `local` that hold nothing on some way here, in order.
    pub(crate) fn empty_of(&self, local: LocalId) -> Vec<Path> {
        let Some(parts) = self.locals.get(&local) else {
            return vec![Path::new(local, Vec::new())];
        };
        let each = parts.empty.iter();
        each.map(|steps| Path::new(local, steps.clone())).collect()
    }

    /// Whether a moved part holds `path` and, when `inside`, whether one is inside it.
    fn moved_over(&self, path: &Path, inside: bool) -> bool {
        self.locals.get(&path.local).is_some_and(|parts| {
            let mut moved = parts.moved.iter();
            moved.any(|it| path.steps.starts_with(it) || (inside && it.starts_with(&path.steps)))
        })
    }

    /// Whether a moved part holds `path`, and is more than it.
    fn moved_around(&self, path: &Path) -> bool {
        self.locals.get(&path.local).is_some_and(|parts| {
            let mut moved = parts.moved.iter();
            moved.any(|it| *it != path.steps && path.steps.starts_with(it))
        })
    }

    /// Where the first moved part that holds `used` or is inside it was moved.
    fn moved_at(&self, used: &Path) -> Option<(Path, Span)> {
        let parts = self.locals.get(&used.local)?;
        let (steps, span) = parts
            .moved_at
            .iter()
            .find(|(it, _)| used.steps.starts_with(it) || it.starts_with(&used.steps))?;
        Some((Path::new(used.local, steps.clone()), *span))
    }

    /// Leaves out each local that holds nothing on any way here and that `unused` says nothing names from here on:
    /// that it was moved tells only a read or a write of it, and none comes (what a drop or the end of its
    /// storage does with it is the same), so it is as one that was never written.
    fn forget(&mut self, unused: impl Fn(LocalId) -> bool) {
        let whole = |parts: &BTreeSet<Vec<Step>>| parts.len() == 1 && parts.contains(&Vec::new());
        self.locals
            .retain(|&local, parts| !(whole(&parts.empty) && whole(&parts.gone) && unused(local)));
    }

    /// The parts of `local`, to change: copied first where another state has them too.
    fn parts(&mut self, local: LocalId) -> &mut Parts {
        let parts = self.locals.entry(local);
        Rc::make_mut(parts.or_insert_with(|| Rc::new(Parts::unwritten())))
    }

    /// Leaves `local` out again where it holds nothing and was not moved.
    fn settle(&mut self, local: LocalId) {
        if self
            .locals
            .get(&local)
            .is_some_and(|parts| parts.is_unwritten())
        {
            self.locals.remove(&local);
        }
    }

    fn take(&mut self, path: Path, span: Span) {
        let parts = self.parts(path.local);
        parts.moved_at.retain(|(it, _)| *it != path.steps);
        parts.moved_at.push((path.steps.clone(), span));
        parts.moved.insert(path.steps.clone());
        self.clear(path);
    }

    /// Leaves `path` with nothing in it, without its having been moved.
    fn clear(&mut self, path: Path) {
        let parts = self.parts(path.local);
        parts.empty.insert(path.steps.clone());
        parts.gone.insert(path.steps);
        self.settle(path.local);
    }

    fn fill(&mut self, path: &Path) {
        let parts = self.parts(path.local);
        remove_inside(&mut parts.moved, &path.steps);
        remove_inside(&mut parts.empty, &path.steps);
        remove_inside(&mut parts.gone, &path.steps);
        parts
            .moved_at
            .retain(|(it, _)| !it.starts_with(&path.steps));
    }

    /// Adds what another way here leaves, and says whether that changed anything. A local that is in only
    /// one of the two is joined with one that holds nothing.
    fn join(&mut self, other: &Self) -> bool {
        let mut changed = false;
        // joined with a local that holds nothing, what holds nothing on some way is all of it
        for (local, parts) in &mut self.locals {
            if !other.locals.contains_key(local) && !parts.empty.contains(&Vec::new()) {
                Rc::make_mut(parts).empty.insert(Vec::new());
                changed = true;
            }
        }
        for (local, theirs) in &other.locals {
            // the same parts, shared: joining them changes nothing
            if self
                .locals
                .get(local)
                .is_some_and(|ours| Rc::ptr_eq(ours, theirs))
            {
                continue;
            }
            let ours = self.parts(*local);
            changed |= ours.join(theirs);
            self.settle(*local);
        }
        changed
    }
}

/// Whether `steps` are among `parts` or inside one of them.
fn covers(parts: &BTreeSet<Vec<Step>>, steps: &[Step]) -> bool {
    // those that are not after it: the ones that hold it are among them
    let mut before = parts.range::<[Step], _>((Bound::Unbounded, Bound::Included(steps)));
    before.any(|it| steps.starts_with(it))
}

/// Takes `steps` and what is inside them out of `parts`.
fn remove_inside(parts: &mut BTreeSet<Vec<Step>>, steps: &[Step]) {
    let inside: Vec<_> = parts
        .range::<[Step], _>((Bound::Included(steps), Bound::Unbounded))
        .take_while(|it| it.starts_with(steps))
        .cloned()
        .collect();
    for it in &inside {
        parts.remove(it);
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
pub(crate) struct Starts {
    pub(crate) states: BTreeMap<usize, (BlockId, State)>,
    /// how much the walk did
    pub(crate) counts: MoveCounts,
}

/// What holds no value where each block that is reached starts.
pub(crate) fn starts(body: &Body) -> Starts {
    let Some((entry, _)) = body.blocks().next() else {
        return Starts {
            states: BTreeMap::new(),
            counts: MoveCounts::default(),
        };
    };
    let mut counts = MoveCounts::default();
    let mut starts = BTreeMap::from([(entry.index(), (entry, State::at_entry(body)))]);
    // the block that comes first in reverse postorder goes next: each block after all that lead to it, except
    // along a loop, so that a block is walked again only for a loop
    let order = body.reverse_postorder();
    let rank = ranks(body, &order);
    let mentions = Mentions::of(body, &order, &rank);
    let mut waiting = BTreeMap::from([(rank[entry.index()], entry)]);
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
        counts.carried += walk.state.size();
        counts.walked += 1;
        let Successors { targets, unwind } = walk.block(block);
        let after = walk.state.clone();
        for (next, state) in targets
            .into_iter()
            .map(|next| (next, after.clone()))
            .chain(unwind)
        {
            walk.state = state;
            walk.state.forget(|local| !mentions.named_from(local, next));
            match starts.entry(next.index()) {
                Entry::Vacant(free) => {
                    free.insert((next, walk.state.clone()));
                    waiting.insert(rank[next.index()], next);
                }
                Entry::Occupied(mut taken) => {
                    if taken.get_mut().1.join(&walk.state) {
                        waiting.insert(rank[next.index()], next);
                    }
                }
            }
        }
    }
    Starts {
        states: starts,
        counts,
    }
}

/// Where a body names its locals, to tell where one can no longer be named.
struct Mentions {
    /// by local: the last place in reverse postorder of a block that names it
    last: HashMap<LocalId, usize>,
    /// by block: the first place in reverse postorder of a block that can be reached from it, itself included
    lowest: Vec<usize>,
}

impl Mentions {
    fn of(body: &Body, order: &[BlockId], rank: &[usize]) -> Self {
        let mut last: HashMap<LocalId, usize> = HashMap::new();
        for (id, block) in body.blocks() {
            let at = rank[id.index()];
            if at == usize::MAX {
                continue;
            }
            let mut name = |local: LocalId| {
                let it = last.entry(local).or_insert(at);
                *it = (*it).max(at);
            };
            named(block, &mut name);
        }
        let mut lowest = rank.to_vec();
        // a loop goes back to a block of a lower place, which the blocks in it can reach again
        loop {
            let mut changed = false;
            for &block in order.iter().rev() {
                let low = body
                    .successors(block)
                    .iter()
                    .map(|next| lowest[next.index()])
                    .fold(lowest[block.index()], usize::min);
                if low < lowest[block.index()] {
                    lowest[block.index()] = low;
                    changed = true;
                }
            }
            if !changed {
                return Self { last, lowest };
            }
        }
    }

    /// Whether a block that names `local` can be reached from `block`, itself included.
    fn named_from(&self, local: LocalId, block: BlockId) -> bool {
        self.last
            .get(&local)
            .is_some_and(|&last| last >= self.lowest[block.index()])
    }
}

/// Each local that `block` names: where its value, or a part of it, is read, written, moved or borrowed. Storage
/// and drops are left out: what they do to a local that holds nothing is the same whether it was moved or not.
fn named(block: &BasicBlock, name: &mut impl FnMut(LocalId)) {
    let operand = |operand: &Operand, name: &mut dyn FnMut(LocalId)| {
        if let Operand::Copy(place) | Operand::Move(place) = operand {
            name(place.local);
        }
    };
    for statement in &block.statements {
        match &statement.kind {
            StatementKind::Assign { place, value } => {
                name(place.local);
                match value {
                    Rvalue::Use(it)
                    | Rvalue::Unary { operand: it, .. }
                    | Rvalue::NegationOverflows(it)
                    | Rvalue::Length(it)
                    | Rvalue::Cast { operand: it, .. }
                    | Rvalue::Unsize { operand: it, .. }
                    | Rvalue::ArraySlice { operand: it, .. } => operand(it, name),
                    Rvalue::Anchored {
                        value: left,
                        anchor: right,
                    }
                    | Rvalue::Binary { left, right, .. }
                    | Rvalue::Overflows { left, right, .. } => {
                        operand(left, name);
                        operand(right, name);
                    }
                    Rvalue::Aggregate { fields, .. }
                    | Rvalue::Variant { fields, .. }
                    | Rvalue::Array(fields)
                    | Rvalue::Tuple(fields) => fields.iter().for_each(|it| operand(it, name)),
                    Rvalue::Reference { place, .. } | Rvalue::Tag(place) => name(place.local),
                    Rvalue::SizeOf(_) => (),
                }
            }
            StatementKind::Forget(it) => operand(it, name),
            StatementKind::StorageLive(_) | StatementKind::StorageDead(_) => (),
        }
    }
    match block.terminator.as_ref().map(|it| &it.kind) {
        Some(TerminatorKind::Switch { value, .. }) => operand(value, name),
        Some(TerminatorKind::Call {
            arguments,
            destination,
            ..
        }) => {
            arguments.iter().for_each(|it| operand(it, name));
            name(destination.local);
        }
        Some(TerminatorKind::Assert { condition, .. }) => operand(condition, name),
        _ => (),
    }
}

/// By block: where it comes in `order`, the reverse postorder of `body`; a block that is not reached comes
/// last.
pub(crate) fn ranks(body: &Body, order: &[BlockId]) -> Vec<usize> {
    let mut rank = vec![usize::MAX; body.block_bound()];
    for (position, &block) in order.iter().enumerate() {
        rank[block.index()] = position;
    }
    rank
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

/// The move faults of `body`, and how much its walk did.
/// The move faults of `body`, how much its walk did, and what becomes of its drops, from the same walk.
pub(crate) fn check(
    body: &Body,
    type_name: &dyn Fn(TypeId) -> String,
) -> (Vec<MoveFault>, MoveCounts, drops::Decisions) {
    let mut walk = Walk {
        type_name,
        body,
        called: called_at(body),
        calling: false,
        state: State::default(),
        faults: Some(Vec::new()),
    };
    let Starts { states, counts } = starts(body);
    for (block, start) in states.values() {
        walk.state = start.clone();
        walk.block(*block);
    }
    let decided = drops::decide(body, &states);
    (walk.faults.unwrap_or_default(), counts, decided)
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
        // of what is behind a reference, only the reference itself is read here
        if self.state.moved_over(&read, !through) {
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
        if self.state.moved_around(&written) {
            self.used_after_move(&written, span);
        }
        self.state.fill(&written);
    }

    /// `UseAfterMove` of `used`, with where it was moved and why that did not copy it.
    fn used_after_move(&mut self, used: &Path, span: Span) {
        let name = self.name_of(used.local);
        let shown = name.as_deref().map(|name| format!("`{name}`"));
        let shown = shown.as_deref().unwrap_or("a value");
        let moved = self.state.moved_at(used);
        let note = moved.as_ref().map(|(path, _)| match path.steps.is_empty() {
            true => {
                let r#type = (self.type_name)(self.body.local(path.local).r#type);
                format!("{shown} is moved, not copied: `{type}` is not `AutoClone`")
            }
            false => format!("the part of {shown} is moved, not copied, not being `AutoClone`"),
        });
        let again = self.calling
            && moved.as_ref().is_some_and(|&(_, moved)| {
                self.called
                    .contains(&(moved.start.line, moved.start.offset))
            });
        let kind = match again {
            true => MoveFaultKind::CalledTwice { name },
            false => MoveFaultKind::UseAfterMove { name },
        };
        let mut fault = MoveFault::new_error(kind, span);
        if let Some((_, moved)) = moved {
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
        .take_while(|projection| !matches!(projection, Projection::Dereference))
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
