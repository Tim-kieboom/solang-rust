//! When a local is in use, for the markers that let LLVM give two locals the same place on the stack.
//!
//! The MIR says it with `StorageLive` and `StorageDead`. A use outside of the markers reads whatever is there, so
//! a local only gets them when it is live at each use on every way there. That leaves out the names of a pattern
//! in a condition: they begin where it matches, and only a `bool` says later that it did.

use std::collections::{HashMap, HashSet};

use mir::{BlockId, Body, LocalId, Operand, Place, Rvalue, StatementKind, TerminatorKind, Unwind};

type Live = HashSet<LocalId>;

/// The locals of `body` whose storage can be marked.
pub(crate) fn marked(body: &Body) -> HashSet<LocalId> {
    let mut marked: Live = body
        .blocks()
        .flat_map(|(_, block)| &block.statements)
        .filter_map(|statement| match statement.kind {
            StatementKind::StorageLive(local) => Some(local),
            _ => None,
        })
        .collect();
    for (id, live) in starts(body) {
        through(body, id, live, |used, live| {
            if !live.contains(&used) {
                marked.remove(&used);
            }
        });
    }
    marked
}

/// What is live at the start of each block that can be reached, on every way to it.
fn starts(body: &Body) -> HashMap<BlockId, Live> {
    let Some((entry, _)) = body.blocks().next() else {
        return HashMap::new();
    };
    let mut starts = HashMap::from([(entry, Live::new())]);
    let mut pending = vec![entry];
    while let Some(id) = pending.pop() {
        let live = through(body, id, starts[&id].clone(), |_, _| ());
        for next in successors(body, id) {
            let joined = match starts.get(&next) {
                Some(known) => known.intersection(&live).copied().collect(),
                None => live.clone(),
            };
            if starts.get(&next) != Some(&joined) {
                starts.insert(next, joined);
                pending.push(next);
            }
        }
    }
    starts
}

/// What is live at the end of the block `id`; `visit` gets every local that is used, and what is live there.
fn through(
    body: &Body,
    id: BlockId,
    mut live: Live,
    mut visit: impl FnMut(LocalId, &Live),
) -> Live {
    let block = body.block(id);
    for statement in &block.statements {
        let used = match &statement.kind {
            StatementKind::StorageLive(local) => {
                live.insert(*local);
                continue;
            }
            StatementKind::StorageDead(local) => {
                live.remove(local);
                continue;
            }
            StatementKind::Assign { place, value } => {
                let mut used = read(value);
                used.push(place.local);
                used
            }
            StatementKind::Forget(operand) => of([operand]),
        };
        for local in used {
            visit(local, &live);
        }
    }
    let used = match block.terminator.as_ref().map(|it| &it.kind) {
        Some(TerminatorKind::Switch { value, .. }) => of([value]),
        Some(TerminatorKind::Assert { condition, .. }) => of([condition]),
        Some(TerminatorKind::Drop { place, .. }) => vec![place.local],
        Some(TerminatorKind::Call {
            arguments,
            destination,
            ..
        }) => {
            let mut used = of(arguments.iter());
            used.push(destination.local);
            used
        }
        Some(TerminatorKind::Return) => vec![body.return_local()],
        _ => Vec::new(),
    };
    for local in used {
        visit(local, &live);
    }
    live
}

fn successors(body: &Body, id: BlockId) -> Vec<BlockId> {
    let cleanup = |unwind: &Unwind| match unwind {
        Unwind::Cleanup(block) => Some(*block),
        Unwind::Continue => None,
    };
    match body.block(id).terminator.as_ref().map(|it| &it.kind) {
        Some(TerminatorKind::Goto(target)) => vec![*target],
        Some(
            TerminatorKind::Assert { target, unwind, .. }
            | TerminatorKind::Drop { target, unwind, .. },
        ) => cleanup(unwind).into_iter().chain([*target]).collect(),
        Some(TerminatorKind::Call { target, unwind, .. }) => {
            cleanup(unwind).into_iter().chain(*target).collect()
        }
        Some(TerminatorKind::Switch {
            cases, otherwise, ..
        }) => {
            let cases = cases.iter().map(|case| case.target);
            cases.chain([*otherwise]).collect()
        }
        _ => Vec::new(),
    }
}

fn read(value: &Rvalue) -> Vec<LocalId> {
    match value {
        Rvalue::Use(operand)
        | Rvalue::Unary { operand, .. }
        | Rvalue::NegationOverflows(operand)
        | Rvalue::Length(operand)
        | Rvalue::Cast { operand, .. }
        | Rvalue::Unsize { operand, .. }
        | Rvalue::ArraySlice { operand, .. } => of([operand]),
        // the anchor lends its lifetime and is not read
        Rvalue::Anchored { value, .. } => of([value]),
        Rvalue::Binary { left, right, .. } | Rvalue::Overflows { left, right, .. } => {
            of([left, right])
        }
        Rvalue::Aggregate { fields, .. }
        | Rvalue::Variant { fields, .. }
        | Rvalue::Array(fields)
        | Rvalue::Tuple(fields) => of(fields.iter()),
        Rvalue::Reference { place, .. } | Rvalue::Tag(place) => vec![place.local],
        Rvalue::SizeOf(_) => Vec::new(),
    }
}

fn of<'a>(operands: impl IntoIterator<Item = &'a Operand>) -> Vec<LocalId> {
    let places = operands.into_iter().filter_map(Operand::place);
    places.map(|place: &Place| place.local).collect()
}
