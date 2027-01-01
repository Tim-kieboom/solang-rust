//! What the body of a closure puts into the values it captures by reference. Where a closure is made, what it
//! borrows is followed from the one capture into the other, wherever it is called later.

use std::collections::{BTreeMap, BTreeSet};

use collect::DefId;
use mir::{Mir, Operand, Place, Projection, Rvalue, StatementKind, TerminatorKind};
use thir::{Closure, Item, Sink, Thir};
use utils::collections::vec_map::VecMapIndex;

use crate::SignatureOf;

/// The captures that each local of a closure's body is derived from, by their position.
type Derived = BTreeMap<usize, BTreeSet<usize>>;

#[derive(Clone, Copy)]
pub(crate) struct Captures<'a> {
    pub thir: &'a Thir,
    pub mir: &'a Mir,
    pub signature_of: SignatureOf<'a>,
}

impl<'a> Captures<'a> {
    /// The captures of `closure` that its body writes into, or hands to a call that may keep something there.
    /// `None` when `closure` is no closure with a body.
    pub fn stored_into(&self, closure: DefId) -> Option<BTreeSet<usize>> {
        let Some(Item::Closure(Closure { .. })) = self.thir.shape(closure) else {
            return None;
        };
        let body = self.mir.body(closure)?;
        let this = body.parameters().first()?.index();
        let mut derived = Derived::new();
        let mut found = BTreeSet::new();
        // until no local is derived from more than it was
        loop {
            let before: usize = derived.values().map(BTreeSet::len).sum();
            for (_, block) in body.blocks() {
                for statement in &block.statements {
                    if let StatementKind::Assign { place, value } = &statement.kind {
                        self.assigned(this, place, value, &mut derived, &mut found);
                    }
                }
                if let Some(TerminatorKind::Call {
                    function,
                    arguments,
                    destination,
                    ..
                }) = block.terminator.as_ref().map(|it| &it.kind)
                {
                    let mut from = BTreeSet::new();
                    for (position, argument) in arguments.iter().enumerate() {
                        let captures = of_operand(this, argument, &derived);
                        if self.may_keep(function.function, position) {
                            found.extend(&captures);
                        }
                        from.extend(captures);
                    }
                    // the result may be a reference into what was handed over
                    if destination.projections.is_empty() && !from.is_empty() {
                        derived
                            .entry(destination.local.index())
                            .or_default()
                            .extend(from);
                    }
                }
            }
            if derived.values().map(BTreeSet::len).sum::<usize>() == before {
                return Some(found);
            }
        }
    }

    fn assigned(
        &self,
        this: usize,
        place: &Place,
        value: &Rvalue,
        derived: &mut Derived,
        found: &mut BTreeSet<usize>,
    ) {
        let mut from = BTreeSet::new();
        match value {
            Rvalue::Reference { place, .. } => from = of_place(this, place, derived),
            Rvalue::Use(operand)
            | Rvalue::Cast { operand, .. }
            | Rvalue::Unsize { operand, .. }
            | Rvalue::ArraySlice { operand, .. }
            | Rvalue::Anchored {
                anchor: operand, ..
            } => {
                from = of_operand(this, operand, derived);
            }
            Rvalue::Aggregate { r#struct, fields } => {
                // a closure in this one stores into what it is given
                let inner = self.stored_into(*r#struct).unwrap_or_default();
                for (position, field) in fields.iter().enumerate() {
                    let captures = of_operand(this, field, derived);
                    if inner.contains(&position) {
                        found.extend(&captures);
                    }
                    from.extend(captures);
                }
            }
            Rvalue::Variant { fields, .. } | Rvalue::Array(fields) | Rvalue::Tuple(fields) => {
                for field in fields.iter() {
                    from.extend(of_operand(this, field, derived));
                }
            }
            _ => (),
        }
        // written through a reference: into what was captured
        let through = place
            .projections
            .iter()
            .any(|it| matches!(it, Projection::Dereference));
        if through {
            found.extend(of_place(this, place, derived));
        } else if !from.is_empty() {
            derived.entry(place.local.index()).or_default().extend(from);
        }
    }

    /// Whether the signature of `function` lets anything be kept behind the argument at `position`; one that
    /// says nothing may.
    fn may_keep(&self, function: DefId, position: usize) -> bool {
        (self.signature_of)(function)
            .and_then(|signature| signature.borrowing.as_ref())
            .is_none_or(|borrowing| {
                borrowing.arguments.iter().any(|argument| {
                    argument
                        .reference
                        .iter()
                        .flatten()
                        .chain(argument.inner.iter())
                        .any(|&sink| sink == Sink::Argument(position))
                })
            })
    }
}

fn of_operand(this: usize, operand: &Operand, derived: &Derived) -> BTreeSet<usize> {
    match operand {
        Operand::Copy(place) | Operand::Move(place) => of_place(this, place, derived),
        Operand::Constant(_) => BTreeSet::new(),
    }
}

/// The captures that `place` is, or is reached through.
fn of_place(this: usize, place: &Place, derived: &Derived) -> BTreeSet<usize> {
    let local = place.local.index();
    if local != this {
        return derived.get(&local).cloned().unwrap_or_default();
    }
    place
        .projections
        .iter()
        .find_map(|projection| match projection {
            Projection::Field { index, .. } => Some(BTreeSet::from([*index])),
            _ => None,
        })
        .unwrap_or_default()
}
