use faults::{Backtrace, FaultMode, Faultable};
use thiserror::Error;
use utils::{define_tagged_enum, span::Span};

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, Error)]
    pub enum MonoFaultKind => MonoFaultTag {
        #[error("instantiation is more than {limit} deep: {chain}")]
        InstantiationTooDeep { limit: usize, chain: Box<str> },
    }
}

#[derive(Debug, Clone)]
pub struct MonoFault {
    pub span: Span,
    pub kind: MonoFaultKind,
    pub mode: FaultMode,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<MonoFaultKind> for MonoFault {
    fn kind(&self) -> &MonoFaultKind {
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

    fn new_fault(kind: MonoFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}
