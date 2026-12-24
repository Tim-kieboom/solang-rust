use faults::{Backtrace, FaultMode, Faultable};
use thiserror::Error;
use utils::{define_tagged_enum, span::Span};

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, Error)]
    pub enum TypeFaultKind => TypeFaultTag {
        #[error("`{what}` is not supported by the type checker yet")]
        NotYetSupported { what: Box<str> },
    }
}

#[derive(Debug, Clone)]
pub struct TypeFault {
    pub span: Span,
    pub kind: TypeFaultKind,
    pub mode: FaultMode,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<TypeFaultKind> for TypeFault {
    fn kind(&self) -> &TypeFaultKind {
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

    fn new_fault(kind: TypeFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}
