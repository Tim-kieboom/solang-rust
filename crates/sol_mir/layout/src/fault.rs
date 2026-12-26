use faults::{Backtrace, FaultMode, Faultable};
use thiserror::Error;
use utils::{define_tagged_enum, span::Span};

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, Error)]
    pub enum LayoutFaultKind => LayoutFaultTag {
        #[error("`{name}` holds itself by value, so it has no size")]
        InfiniteSize { name: Box<str> },
        #[error("`{name}` is larger than the target can address")]
        TypeTooLarge { name: Box<str> },
    }
}

#[derive(Debug, Clone)]
pub struct LayoutFault {
    pub span: Span,
    pub kind: LayoutFaultKind,
    pub mode: FaultMode,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<LayoutFaultKind> for LayoutFault {
    fn kind(&self) -> &LayoutFaultKind {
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

    fn new_fault(kind: LayoutFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}
