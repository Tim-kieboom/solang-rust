#[cfg(debug_assertions)]
use faults::Backtrace;
use faults::{Details, FaultMode, Faultable};
use thiserror::Error;
use utils::{define_tagged_enum, span::Span};

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, Error)]
    pub enum ConstFaultKind => ConstFaultTag {
        #[error("this constant needs its own value: {chain}")]
        ConstCycle { chain: Box<str> },
        #[error("working out `{name}` takes more than {limit} steps: {chain}")]
        ConstFuelExhausted { name: Box<str>, limit: u64, chain: Box<str> },
        #[error("working out `{name}` nests more than {limit} calls")]
        ConstDepth { name: Box<str>, limit: usize },
        #[error("working out `{name}` panics: {message}")]
        ConstPanic { name: Box<str>, message: Box<str> },
        #[error("working out `{name}` overflows")]
        ConstOverflow { name: Box<str> },
        #[error("working out `{name}` divides by zero")]
        ConstDivideByZero { name: Box<str> },
    }
}

#[derive(Debug, Clone)]
pub struct ConstFault {
    pub span: Span,
    pub kind: ConstFaultKind,
    pub mode: FaultMode,
    pub details: Details,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<ConstFaultKind> for ConstFault {
    fn kind(&self) -> &ConstFaultKind {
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

    fn new_fault(kind: ConstFaultKind, span: Span, mode: FaultMode) -> Self {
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
