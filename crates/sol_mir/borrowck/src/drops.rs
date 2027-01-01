//! Drop elaboration (GRAMMAR 5.16): a drop of what every way there has moved away is taken out, one that
//! only some ways moved asks a flag, a `bool` local that says whether the part holds a value.

use std::collections::BTreeMap;

use mir::{
    BlockId, Body, Constant, ConstantKind, Local, LocalId, MovedPart, MovedWhen, Operand, Place,
    Rvalue, Statement, StatementKind, Terminator, TerminatorKind,
};
use thir::TypeId;
use utils::{collections::vec_map::VecMapIndex, span::Span};
use vocab::Literal;

use crate::MoveCounts;
use crate::moves::{self, Path, State};

/// What becomes of the drop that ends each block of a body that has one to change.
pub(crate) type Decisions = Vec<(BlockId, Decided)>;

/// What becomes of the drop that ends a block.
pub(crate) enum Decided {
    /// nothing is left to drop
    Gone(BlockId),
    /// these parts are left alone, the flagged ones only when their flag says so
    Without(Vec<(Vec<mir::Step>, Option<Path>)>),
}

struct Flag {
    path: Path,
    local: LocalId,
}

/// Elaborates the drops of `body`, and gives how much the move walk did.
pub(crate) fn elaborate(body: &mut Body, bool: TypeId) -> MoveCounts {
    let moves::Starts { states, counts } = moves::starts(body);
    let decided = decide(body, &states);
    apply(body, decided, bool);
    counts
}

/// Changes the drops of `body` as `decided` says, with the flags that takes.
pub(crate) fn apply(body: &mut Body, decided: Decisions, bool: TypeId) {
    let mut flags: Vec<Flag> = Vec::new();
    for (_, what) in &decided {
        let Decided::Without(parts) = what else {
            continue;
        };
        for path in parts.iter().filter_map(|(_, path)| path.as_ref()) {
            if flags.iter().all(|flag| &flag.path != path) {
                let span = body.local(path.local).span;
                let local = body.alloc_local(Local {
                    name: None,
                    mutable: ast::Mutable::Mut,
                    r#type: bool,
                    span,
                });
                flags.push(Flag {
                    path: path.clone(),
                    local,
                });
            }
        }
    }
    if !flags.is_empty() {
        keep_flags(body, &flags, bool);
    }

    for (block, what) in decided {
        let Some(terminator) = &mut body.block_mut(block).terminator else {
            continue;
        };
        match what {
            Decided::Gone(target) => terminator.kind = TerminatorKind::Goto(target),
            Decided::Without(parts) => {
                let TerminatorKind::Drop { moved, .. } = &mut terminator.kind else {
                    continue;
                };
                *moved = parts
                    .into_iter()
                    .map(|(path, flagged)| {
                        let flag =
                            flagged.and_then(|path| flags.iter().find(|flag| flag.path == path));
                        let when =
                            flag.map_or(MovedWhen::Always, |flag| MovedWhen::Unless(flag.local));
                        MovedPart {
                            path: path.into(),
                            when,
                        }
                    })
                    .collect();
            }
        }
    }
}

/// What becomes of each drop of `body`, where `starts` is what holds no value where each block starts.
pub(crate) fn decide(body: &Body, starts: &BTreeMap<usize, (BlockId, State)>) -> Decisions {
    let mut decided = Vec::new();
    for (id, block) in body.blocks() {
        let Some(TerminatorKind::Drop { place, target, .. }) =
            block.terminator.as_ref().map(|it| &it.kind)
        else {
            continue;
        };
        let Some((_, start)) = starts.get(&id.index()) else {
            // no way leads here
            decided.push((id, Decided::Gone(*target)));
            continue;
        };
        // what is behind a reference cannot be moved away
        let (dropped, false) = Path::of(place) else {
            continue;
        };
        let state = moves::at_end(body, id, start.clone());
        if state.is_gone(&dropped) {
            decided.push((id, Decided::Gone(*target)));
        } else {
            let parts = moved_parts(&state, &dropped);
            if !parts.is_empty() {
                decided.push((id, Decided::Without(parts)));
            }
        }
    }
    decided
}

/// What of `dropped` may have been moved away: each part, from `dropped` on, with the path to flag when it is
/// only some ways here that moved it.
fn moved_parts(state: &State, dropped: &Path) -> Vec<(Vec<mir::Step>, Option<Path>)> {
    state
        .empty_of(dropped.local)
        .into_iter()
        .filter(|path| path.holds(dropped) || dropped.holds(path))
        .map(|path| {
            let inside = path.steps.get(dropped.steps.len()..).unwrap_or_default();
            let flagged = (!state.is_gone(&path)).then(|| path.clone());
            (inside.to_vec(), flagged)
        })
        .collect()
}

/// Sets each flag where its path is written or moved.
fn keep_flags(body: &mut Body, flags: &[Flag], bool: TypeId) {
    let set = |flag: &Flag, holds: bool, span: Span| Statement {
        kind: StatementKind::Assign {
            place: Place::local(flag.local),
            value: Rvalue::Use(Operand::Constant(Constant {
                kind: ConstantKind::Literal(Literal::Bool(holds)),
                r#type: bool,
            })),
        },
        span,
        written: span,
    };
    let blocks: Vec<_> = body.blocks().map(|(id, _)| id).collect();
    for (position, &id) in blocks.iter().enumerate() {
        let block = body.block(id);
        let mut statements = Vec::with_capacity(block.statements.len());
        // the first block starts them off
        if position == 0 {
            let span = block
                .terminator
                .as_ref()
                .map_or_else(Span::new_error, |it| it.span);
            statements.extend(flags.iter().map(|flag| {
                let holds = body.parameters().contains(&flag.path.local);
                set(flag, holds, span)
            }));
        }
        for statement in &block.statements {
            let (moved, written, ended) = effects(&statement.kind);
            statements.push(statement.clone());
            for flag in flags {
                if moved.iter().any(|path| path.holds(&flag.path)) || ended == Some(flag.path.local)
                {
                    statements.push(set(flag, false, statement.span));
                }
                if written.as_ref().is_some_and(|path| path.holds(&flag.path)) {
                    statements.push(set(flag, true, statement.span));
                }
            }
        }

        let mut terminator = block.terminator.clone();
        let mut after = Vec::new();
        if let Some(terminator) = &terminator {
            let moved = terminator_moves(&terminator.kind);
            for flag in flags {
                if moved.iter().any(|path| path.holds(&flag.path)) {
                    statements.push(set(flag, false, terminator.span));
                }
            }
            if let TerminatorKind::Call { destination, .. } = &terminator.kind
                && let (written, false) = Path::of(destination)
            {
                after = flags
                    .iter()
                    .filter(|flag| written.holds(&flag.path))
                    .map(|flag| set(flag, true, terminator.span))
                    .collect();
            }
        }
        // what a call writes is there on the way it returns, which gets a block of its own for that
        if !after.is_empty()
            && let Some(Terminator { kind, span }) = &mut terminator
            && let TerminatorKind::Call {
                target: Some(target),
                ..
            } = kind
        {
            let between = body.alloc_block();
            let block = body.block_mut(between);
            block.statements = after;
            block.terminator = Some(Terminator {
                kind: TerminatorKind::Goto(*target),
                span: *span,
            });
            *target = between;
        }
        let block = body.block_mut(id);
        block.statements = statements;
        block.terminator = terminator;
    }
}

/// What a statement moves, what it writes, and the local it begins or ends.
fn effects(kind: &StatementKind) -> (Vec<Path>, Option<Path>, Option<LocalId>) {
    match kind {
        StatementKind::Assign { place, value } => {
            let (written, through) = Path::of(place);
            (value_moves(value), (!through).then_some(written), None)
        }
        StatementKind::Forget(operand) => (operand_moves([operand]), None, None),
        StatementKind::StorageLive(local) | StatementKind::StorageDead(local) => {
            (Vec::new(), None, Some(*local))
        }
    }
}

fn value_moves(value: &Rvalue) -> Vec<Path> {
    match value {
        Rvalue::Use(operand)
        | Rvalue::Unary { operand, .. }
        | Rvalue::NegationOverflows(operand)
        | Rvalue::Length(operand)
        | Rvalue::Cast { operand, .. }
        | Rvalue::Unsize { operand, .. }
        | Rvalue::ArraySlice { operand, .. } => operand_moves([operand]),
        Rvalue::Anchored { value, anchor } => operand_moves([value, anchor]),
        Rvalue::Binary { left, right, .. } | Rvalue::Overflows { left, right, .. } => {
            operand_moves([left, right])
        }
        Rvalue::Aggregate { fields, .. }
        | Rvalue::Variant { fields, .. }
        | Rvalue::Array(fields)
        | Rvalue::Tuple(fields) => operand_moves(fields.iter()),
        Rvalue::Reference { .. } | Rvalue::Tag(_) | Rvalue::SizeOf(_) => Vec::new(),
    }
}

fn terminator_moves(kind: &TerminatorKind) -> Vec<Path> {
    match kind {
        TerminatorKind::Switch { value, .. } => operand_moves([value]),
        TerminatorKind::Call { arguments, .. } => operand_moves(arguments.iter()),
        TerminatorKind::Assert { condition, .. } => operand_moves([condition]),
        _ => Vec::new(),
    }
}

fn operand_moves<'a>(operands: impl IntoIterator<Item = &'a Operand>) -> Vec<Path> {
    operands
        .into_iter()
        .filter_map(|operand| match operand {
            Operand::Move(place) => Some(Path::of(place)),
            Operand::Copy(_) | Operand::Constant(_) => None,
        })
        .filter_map(|(path, through)| (!through).then_some(path))
        .collect()
}
