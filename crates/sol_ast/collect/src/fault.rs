use thiserror::Error;
use utils::{
    fault::{Backtrace, FaultMode, Faultable},
    span::Span,
};

use crate::Namespace;

#[derive(Debug, Clone, Error)]
pub enum CollectFaultKind {
    #[error(
        "the {namespace} `{name}` is defined twice in this package (first at {first}); both can be seen from one file"
    )]
    DuplicateItem {
        name: Box<str>,
        namespace: Namespace,
        first: Span,
    },
}

#[derive(Debug, Clone)]
pub struct CollectFault {
    pub span: Span,
    pub kind: CollectFaultKind,
    pub mode: FaultMode,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<CollectFaultKind> for CollectFault {
    fn kind(&self) -> &CollectFaultKind {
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

    fn new_fault(kind: CollectFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}
