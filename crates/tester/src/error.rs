use collect::CollectFaultKind;
use compiler::DriverFaultKind;
use resolve::ResolveFaultKind;
use thiserror::Error;
#[cfg(debug_assertions)]
use utils::fault::Backtrace;
use utils::{
    fault::{FaultMode, Faultable},
    span::Span,
};

pub type MolResult<T = ()> = Result<T, MolFault>;

pub struct MolFault {
    span: Span,
    mode: FaultMode,
    kind: MolFaultKind,
    #[cfg(debug_assertions)]
    backtrace: Backtrace,
}
impl Faultable<MolFaultKind> for MolFault {
    fn kind(&self) -> &MolFaultKind {
        &self.kind
    }

    fn span(&self) -> &Span {
        &self.span
    }

    fn mode(&self) -> &FaultMode {
        &self.mode
    }

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &utils::fault::Backtrace {
        &self.backtrace
    }

    fn new_fault(kind: MolFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            mode,
            kind,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}

#[derive(Debug, Clone, Error)]
pub enum MolFaultKind {
    #[error("{0}")]
    Reader(#[from] ast::PathError),

    #[error("{0}")]
    Token(#[from] tokenizer::error::TokenFaultKind),
    #[error("{0}")]
    Ast(#[from] ast::FaultKind),
    #[error("{0}")]
    Driver(#[from] DriverFaultKind),
    #[error("{0}")]
    Collect(#[from] CollectFaultKind),
    #[error("{0}")]
    Resolve(#[from] ResolveFaultKind),
}
impl From<compiler::CompileFault> for MolFault {
    fn from(value: compiler::CompileFault) -> Self {
        let mode = value.mode();
        let span = *value.span();
        #[cfg(debug_assertions)]
        let backtrace;

        let kind = match value {
            compiler::CompileFault::Parse(fault) => {
                #[cfg(debug_assertions)]
                {
                    backtrace = fault.backtrace;
                }
                fault.kind.into()
            }
            compiler::CompileFault::Driver(fault) => {
                #[cfg(debug_assertions)]
                {
                    backtrace = fault.backtrace;
                }
                fault.kind.into()
            }
            compiler::CompileFault::Collect(fault) => {
                #[cfg(debug_assertions)]
                {
                    backtrace = fault.backtrace;
                }
                fault.kind.into()
            }
            compiler::CompileFault::Resolve(fault) => {
                #[cfg(debug_assertions)]
                {
                    backtrace = fault.backtrace;
                }
                fault.kind.into()
            }
        };

        Self {
            kind,
            mode,
            span,
            #[cfg(debug_assertions)]
            backtrace,
        }
    }
}
impl From<ast::Fault> for MolFault {
    fn from(value: ast::Fault) -> Self {
        Self {
            kind: value.kind.into(),
            mode: value.mode,
            span: value.span,
            #[cfg(debug_assertions)]
            backtrace: value.backtrace,
        }
    }
}
impl From<tokenizer::error::TokenFault> for MolFault {
    fn from(value: tokenizer::error::TokenFault) -> Self {
        Self {
            kind: value.kind.into(),
            mode: value.mode,
            span: value.span,
            #[cfg(debug_assertions)]
            backtrace: value.backtrace,
        }
    }
}
