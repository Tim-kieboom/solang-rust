//! Which faults are worth telling, decided body by body: what a stage finds wrong in an item that an earlier
//! one could not read is mostly that same mistake again, and in another item it is a mistake of its own.

use faults::FaultMode;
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
            .filter(|item| {
                item.path == span.path
                    && at(item.start) <= at(span.start)
                    && at(span.start) < at(item.end)
            })
            .max_by_key(|item| at(item.start))
            .copied()
    }
}
