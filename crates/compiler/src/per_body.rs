//! Which faults are worth telling, decided body by body: what a stage finds wrong in an item that an earlier
//! one could not read is mostly that same mistake again, and in another item it is a mistake of its own.

use faults::FaultMode;
use lowering::LowerFaultKind;
use resolve::ResolveFaultKind;
use utils::span::{Span, SpanLine};

use crate::CompileFault;

/// Where the items of a crate are written.
pub(crate) struct Items(Vec<Span>);

impl Items {
    pub(crate) fn of(hir: &hir::Hir) -> Self {
        Self(hir.items().map(|item| item.span).collect())
    }

    /// `faults` without those in an item that one of the errors of `earlier` is in. What is in no item is
    /// kept.
    pub(crate) fn untouched(
        &self,
        faults: impl IntoIterator<Item = CompileFault>,
        earlier: &[CompileFault],
    ) -> Vec<CompileFault> {
        let broken: Vec<_> = earlier
            .iter()
            .filter(|fault| fault.mode() == FaultMode::Error)
            .filter_map(|fault| self.innermost(*fault.span()))
            .collect();
        faults
            .into_iter()
            .filter(|fault| {
                self.innermost(*fault.span())
                    .is_none_or(|item| !broken.contains(&item))
            })
            .collect()
    }

    /// The item that `span` is in, the inner one of two.
    fn innermost(&self, span: Span) -> Option<Span> {
        let at = |line: SpanLine| (line.line, line.offset);
        self.0
            .iter()
            .filter(|item| holds(**item, span))
            .max_by_key(|item| at(item.start))
            .copied()
    }
}

/// `faults` without the `UnknownName` of a type that one of them could not find to add a method to: lowering
/// reads the same receiver again.
pub(crate) fn without_missing_receivers(mut faults: Vec<CompileFault>) -> Vec<CompileFault> {
    let missing: Vec<_> = faults
        .iter()
        .filter_map(missing_receiver)
        .map(|(name, method)| (name.to_owned(), method))
        .collect();
    faults.retain(|fault| {
        unknown_name(fault).is_none_or(|(name, at)| {
            !missing
                .iter()
                .any(|(missing, method)| missing == name && holds(*method, at))
        })
    });
    faults
}

/// The type an `UnresolvedType` names, and the method it was said of.
fn missing_receiver(fault: &CompileFault) -> Option<(&str, Span)> {
    let CompileFault::Resolve(fault) = fault else {
        return None;
    };
    match &fault.kind {
        ResolveFaultKind::UnresolvedType { name } => Some((name, fault.span)),
        _ => None,
    }
}

fn unknown_name(fault: &CompileFault) -> Option<(&str, Span)> {
    let CompileFault::Lower(fault) = fault else {
        return None;
    };
    match &fault.kind {
        LowerFaultKind::UnknownName { name }
        | LowerFaultKind::Resolve(ResolveFaultKind::UnknownName { name }) => {
            Some((name, fault.span))
        }
        _ => None,
    }
}

/// Whether `inner` starts in `outer`.
fn holds(outer: Span, inner: Span) -> bool {
    let at = |line: SpanLine| (line.line, line.offset);
    outer.path == inner.path
        && at(outer.start) <= at(inner.start)
        && at(inner.start) < at(outer.end)
}
