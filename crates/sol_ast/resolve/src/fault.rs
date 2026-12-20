use thiserror::Error;
use utils::{
    fault::{Backtrace, FaultMode, Faultable},
    span::Span,
};

#[derive(Debug, Clone, Error)]
pub enum ResolveFaultKind {
    #[error("`{name}` is not a dependency of this crate")]
    UnknownCrate { name: Box<str> },
    #[error("there is no package `{name}` here")]
    UnknownPackage { name: Box<str> },
    #[error("there is no item `{name}` here")]
    UnknownItem { name: Box<str> },
    #[error("`{name}` is private and cannot be used from here")]
    PrivateItem { name: Box<str> },
    #[error("a crate or a package is no value: name an item of it")]
    PathNotValue,
}

#[derive(Debug, Clone)]
pub struct ResolveFault {
    pub span: Span,
    pub kind: ResolveFaultKind,
    pub mode: FaultMode,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<ResolveFaultKind> for ResolveFault {
    fn kind(&self) -> &ResolveFaultKind {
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

    fn new_fault(kind: ResolveFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}
