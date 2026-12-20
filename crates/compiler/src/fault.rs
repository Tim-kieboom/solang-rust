//! The faults of the whole compiler. Every stage has a fault type of its own (the parser's is [`ast::Fault`]);
//! [`CompileFault`] wraps them so that one list can hold them all, and the driver's own faults live here.

use std::{fmt::Display, path::Path, sync::Arc};

use ast::{GlobalContext, PathError};
use collect::CollectFault;
use resolve::ResolveFault;
use thiserror::Error;
use utils::{
    collections::id_arena::IdArena,
    fault::{Backtrace, DisplayErrorMode, FaultMode, Faultable},
    span::{FileId, Span},
};

use crate::ParsedCrate;

/// What went wrong while looking for the files of a crate.
#[derive(Debug, Clone, Error)]
pub enum DriverFaultKind {
    #[error("{0}")]
    Io(#[from] PathError),

    #[error("a crate needs a `main.sol` or a `lib.sol` in its `src` folder")]
    MissingCrateRoot,
}

#[derive(Debug, Clone)]
pub struct DriverFault {
    pub span: Span,
    pub kind: DriverFaultKind,
    pub mode: FaultMode,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<DriverFaultKind> for DriverFault {
    fn kind(&self) -> &DriverFaultKind {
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

    fn new_fault(kind: DriverFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}

/// A fault of any stage. A new stage adds a variant here.
#[derive(Debug, Clone)]
pub enum CompileFault {
    Driver(DriverFault),
    Parse(ast::Fault),
    Collect(CollectFault),
    Resolve(ResolveFault),
}

impl CompileFault {
    pub fn mode(&self) -> FaultMode {
        match self {
            Self::Driver(fault) => fault.mode,
            Self::Parse(fault) => fault.mode,
            Self::Collect(fault) => fault.mode,
            Self::Resolve(fault) => fault.mode,
        }
    }

    pub fn span(&self) -> &Span {
        match self {
            Self::Driver(fault) => &fault.span,
            Self::Parse(fault) => &fault.span,
            Self::Collect(fault) => &fault.span,
            Self::Resolve(fault) => &fault.span,
        }
    }

    /// The message of the fault without its position.
    pub fn message(&self) -> String {
        match self {
            Self::Driver(fault) => fault.kind.to_string(),
            Self::Parse(fault) => fault.kind.to_string(),
            Self::Collect(fault) => fault.kind.to_string(),
            Self::Resolve(fault) => fault.kind.to_string(),
        }
    }

    /// The fault as it is shown to the user, with the file and the line when the span has them.
    pub fn display(&self, files: &IdArena<FileId, Arc<Path>>, mode: DisplayErrorMode) -> String {
        match self {
            Self::Driver(fault) => fault.to_display(files, mode).to_string(),
            Self::Parse(fault) => fault.to_display(files, mode).to_string(),
            Self::Collect(fault) => fault.to_display(files, mode).to_string(),
            Self::Resolve(fault) => fault.to_display(files, mode).to_string(),
        }
    }
}

impl Display for CompileFault {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message())
    }
}

impl From<DriverFault> for CompileFault {
    fn from(fault: DriverFault) -> Self {
        Self::Driver(fault)
    }
}

impl From<CollectFault> for CompileFault {
    fn from(fault: CollectFault) -> Self {
        Self::Collect(fault)
    }
}

impl From<ResolveFault> for CompileFault {
    fn from(fault: ResolveFault) -> Self {
        Self::Resolve(fault)
    }
}

impl From<ast::Fault> for CompileFault {
    fn from(fault: ast::Fault) -> Self {
        Self::Parse(fault)
    }
}

/// Every fault of `parsed` and of the crate it was parsed into: the driver's first, then the parser's.
pub fn compile_faults(parsed: &ParsedCrate, context: &GlobalContext) -> Vec<CompileFault> {
    let driver = parsed.faults.iter().cloned().map(CompileFault::Driver);
    let parser = context
        .root_crate()
        .faults
        .iter()
        .cloned()
        .map(CompileFault::Parse);
    driver.chain(parser).collect()
}
