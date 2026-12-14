use ast::{Fault, FaultKind};
use utils::{
    fault::{FaultMode, Faultable},
    span::Span,
};

/// Zero-sized marker: "a fault was already recorded, unwind to a recovery point".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abort;

pub type AbortResult<T> = Result<T, Abort>;

/// Errors and warnings of one parse. The cursor pushes lexical faults into the same vector, so there is
/// one channel and one order (source order of detection).
pub type Diagnostics = Vec<Fault>;

/// Recording faults into [`Diagnostics`].
pub trait Report {
    /// Records an error and returns the [`Abort`] to propagate with `Err(..)` / `?`.
    #[must_use = "propagate the Abort (`return Err(..)`), or the parser carries on after an error"]
    fn error(&mut self, kind: impl Into<FaultKind>, span: Span) -> Abort;

    /// Records a warning; the parse continues.
    fn warning(&mut self, kind: impl Into<FaultKind>, span: Span);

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

    fn has_errors(&self) -> bool {
        self.iter().any(|fault| fault.mode == FaultMode::Error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fault whose message is easy to recognise: "`<name>` is not supported yet".
    fn custom(name: &str) -> FaultKind {
        FaultKind::Unsupported(name.into())
    }

    #[test]
    fn error_records_once_and_returns_abort() {
        let mut diag = Diagnostics::new();
        let abort = diag.error(custom("bad"), Span::new_error());
        assert_eq!(abort, Abort);
        assert_eq!(diag.len(), 1);
        assert_eq!(diag[0].mode, FaultMode::Error);
        assert!(diag.has_errors());
    }

    #[test]
    fn warning_is_recorded_but_is_not_an_error() {
        let mut diag = Diagnostics::new();
        diag.warning(custom("careful"), Span::new_error());
        assert_eq!(diag.len(), 1);
        assert_eq!(diag[0].mode, FaultMode::Warning);
        assert!(!diag.has_errors());
    }

    #[test]
    fn faults_keep_detection_order() {
        let mut diag = Diagnostics::new();
        diag.warning(custom("first"), Span::new_error());
        let _ = diag.error(custom("second"), Span::new_error());
        let msgs: Vec<_> = diag.iter().map(|f| f.kind.to_string()).collect();
        assert_eq!(
            msgs,
            ["first is not supported yet", "second is not supported yet"]
        );
    }

    #[test]
    fn abort_propagates_with_question_mark() {
        fn inner(diag: &mut Diagnostics) -> AbortResult<u8> {
            Err(diag.error(custom("x"), Span::new_error()))
        }
        fn outer(diag: &mut Diagnostics) -> AbortResult<u8> {
            let v = inner(diag)?;
            Ok(v + 1)
        }

        let mut diag = Diagnostics::new();
        assert_eq!(outer(&mut diag), Err(Abort));
        assert_eq!(diag.len(), 1); // recorded once, not again by the caller
    }
}
