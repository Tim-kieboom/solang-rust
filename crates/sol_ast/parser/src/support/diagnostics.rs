use crate::{Fault, FaultKind};
use faults::Faultable;
use utils::span::Span;

/// Zero-sized marker: "a fault was already recorded, unwind to a recovery point".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Abort;

pub(crate) type AbortResult<T = ()> = Result<T, Abort>;

/// Recording faults. The cursor pushes lexical faults into the same vector, so there is one channel and one
/// order (source order of detection).
pub(crate) trait Report {
    /// Records an error and returns the [`Abort`] to propagate with `Err(..)` / `?`.
    #[must_use = "propagate the Abort (`return Err(..)`), or the parser carries on after an error"]
    fn error(&mut self, kind: impl Into<FaultKind>, span: Span) -> Abort;

    /// Records a warning; the parse continues. No parser rule warns since O118 made `mut add()` a fault, but
    /// the channel stays: the grammar has lints (GRAMMAR 4.1, `UnusedBinding`).
    #[allow(dead_code)]
    fn warning(&mut self, kind: impl Into<FaultKind>, span: Span);
}

impl Report for Vec<Fault> {
    fn error(&mut self, kind: impl Into<FaultKind>, span: Span) -> Abort {
        self.push(Fault::new_error(kind, span));
        Abort
    }

    fn warning(&mut self, kind: impl Into<FaultKind>, span: Span) {
        self.push(Fault::new_warning(kind, span));
    }
}
