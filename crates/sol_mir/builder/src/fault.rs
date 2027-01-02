//! The faults of the builder: a body that typeck accepted and that cannot be lowered yet.
#[cfg(debug_assertions)]
use faults::Backtrace;
use faults::{Details, FaultMode, Faultable};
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
    pub details: Details,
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

    fn name(&self) -> &'static str {
        self.kind.name()
    }

    fn details(&self) -> &Details {
        &self.details
    }

    fn details_mut(&mut self) -> &mut Details {
        &mut self.details
    }

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }

    fn new_fault(kind: BuildFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            details: Details::default(),
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}
