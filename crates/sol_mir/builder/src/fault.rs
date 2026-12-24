//! The faults of the builder: a body that typeck accepted and that cannot be lowered yet.

use faults::{Backtrace, FaultMode, Faultable};
use thiserror::Error;
use utils::{define_tagged_enum, span::Span};

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, Error)]
    pub enum BuildFaultKind => BuildFaultTag {
        #[error("{what} is not supported by the compiler yet")]
        NotYetSupported { what: Box<str> },
    }
}

#[derive(Debug, Clone)]
pub struct BuildFault {
    pub span: Span,
    pub kind: BuildFaultKind,
    pub mode: FaultMode,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<BuildFaultKind> for BuildFault {
    fn kind(&self) -> &BuildFaultKind {
        &self.kind
    }

    fn span(&self) -> &Span {
        &self.span
    }

    fn mode(&self) -> &FaultMode {
        &self.mode
    }

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }

    fn new_fault(kind: BuildFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}
