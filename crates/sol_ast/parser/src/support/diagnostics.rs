use ast::{Fault, FaultKind};
#[cfg(test)]
use utils::fault::FaultMode;
use utils::{fault::Faultable, span::Span};

/// Zero-sized marker: "a fault was already recorded, unwind to a recovery point".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Abort;

pub(crate) type AbortResult<T> = Result<T, Abort>;

/// Errors and warnings of one parse. The cursor pushes lexical faults into the same vector, so there is
/// one channel and one order (source order of detection).
#[cfg(test)]
pub(crate) type Diagnostics = Vec<Fault>;

/// Recording faults into [`Diagnostics`].
pub(crate) trait Report {
    /// Records an error and returns the [`Abort`] to propagate with `Err(..)` / `?`.
    #[must_use = "propagate the Abort (`return Err(..)`), or the parser carries on after an error"]
    fn error(&mut self, kind: impl Into<FaultKind>, span: Span) -> Abort;

    /// Records a warning; the parse continues.
    fn warning(&mut self, kind: impl Into<FaultKind>, span: Span);

    #[cfg(test)]
    fn has_errors(&self) -> bool;
}

impl Report for Vec<Fault> {
    fn error(&mut self, kind: impl Into<FaultKind>, span: Span) -> Abort {
        self.push(Fault::new_error(kind, span));
        Abort
    }

    fn warning(&mut self, kind: impl Into<FaultKind>, span: Span) {
        self.push(Fault::new_warning(kind, span));
    }

    #[cfg(test)]
    fn has_errors(&self) -> bool {
        self.iter().any(|fault| fault.mode == FaultMode::Error)
    }
}
