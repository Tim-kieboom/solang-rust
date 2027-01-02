//! The faults of the whole compiler. Every stage has a fault type of its own (the parser's is [`parser::Fault`]);
//! [`CompileFault`] wraps them so that one list can hold them all, and the driver's own faults live here.

#[cfg(debug_assertions)]
use faults::Backtrace;
use faults::{Details, DisplayErrorMode, FaultMode, Faultable};
use std::{fmt::Display, path::PathBuf};

use crate::ConstFault;
use collect::CollectFault;
use resolve::ResolveFault;
use thiserror::Error;
use utils::define_tagged_enum;
use utils::span::Span;

/// An I/O error and the path it happened at.
#[derive(Debug, Clone, Error)]
#[error("error: {io_error} at path: {path:?}")]
pub struct PathError {
    pub path: PathBuf,
    pub io_error: Box<str>,
}

impl PathError {
    pub fn new(io: std::io::Error, path: impl Into<PathBuf>) -> Self {
        Self {
            io_error: io.to_string().into_boxed_str(),
            path: path.into(),
        }
    }
}

define_tagged_enum! {
    /// What went wrong while looking for the files of a crate.
    #[derive(Debug, Clone, Error)]
    pub enum DriverFaultKind => DriverFaultTag {
        #[error("{0}")]
        Io(#[from] PathError),

        #[error("the crate in `{}` needs a `main` or a `lib` file (`.sol` or `.gol`) in its `src` folder", .0.display())]
        MissingCrateRoot(std::path::PathBuf),

        /// `.sol` and `.gol` files in one package (GOL.md 1, `MixedPackage`).
        #[error("`{}` has `.sol` and `.gol` files: move the sol files into a package of their own", .0.display())]
        MixedPackage(std::path::PathBuf),

        /// The `main` of a binary takes nothing and returns nothing (GRAMMAR 5.19).
        #[error("`main` takes no parameters and returns nothing")]
        BadMainSignature,

        /// A binary has a `pub main` in its root package (GRAMMAR 5.19).
        #[error("the crate has no `pub main`, so it has no entry point")]
        MissingMain,

        #[error("a library has no `pub main`: a binary has its `main` in `src/main.sol`")]
        MainInLibrary,

        /// What the driver reads of a source and does not build yet.
        #[error("{0} is not supported yet")]
        NotYetSupported(Box<str>),

        /// The compiler's own bookkeeping failed, for example an id that names no crate. Not a fault of the
        /// source text.
        #[error("internal error: {0}")]
        Internal(Box<str>),
    }
}

#[derive(Debug, Clone)]
pub struct DriverFault {
    pub span: Span,
    pub kind: DriverFaultKind,
    pub mode: FaultMode,
    pub details: Details,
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

    fn new_fault(kind: DriverFaultKind, span: Span, mode: FaultMode) -> Self {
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

/// A fault of any stage. A new stage adds a variant here.
#[derive(Debug, Clone)]
pub enum CompileFault {
    Driver(DriverFault),
    Parse(parser::Fault),
    Collect(CollectFault),
    Resolve(ResolveFault),
    Lower(lowering::LowerFault),
    Type(typeck::TypeFault),
    Layout(layout::LayoutFault),
    Build(builder::BuildFault),
    Move(borrowck::MoveFault),
    Mono(mono::MonoFault),
    Const(ConstFault),
}

impl CompileFault {
    /// Marks where the template whose instance has this type fault is used.
    pub(crate) fn used_at(&mut self, span: Span, note: &str) {
        if let Self::Type(fault) = self {
            *fault = fault.clone().with_label(span, note);
        }
    }

    pub fn mode(&self) -> FaultMode {
        match self {
            Self::Driver(fault) => fault.mode,
            Self::Parse(fault) => fault.mode,
            Self::Collect(fault) => fault.mode,
            Self::Resolve(fault) => fault.mode,
            Self::Lower(fault) => fault.mode,
            Self::Type(fault) => fault.mode,
            Self::Layout(fault) => fault.mode,
            Self::Mono(fault) => fault.mode,
            Self::Const(fault) => fault.mode,
            Self::Build(fault) => fault.mode,
            Self::Move(fault) => fault.mode,
        }
    }

    /// The name of the fault, as GRAMMAR and `explain` write it.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Driver(fault) => fault.name(),
            Self::Parse(fault) => fault.name(),
            Self::Collect(fault) => fault.name(),
            Self::Resolve(fault) => fault.name(),
            Self::Lower(fault) => fault.name(),
            Self::Type(fault) => fault.name(),
            Self::Layout(fault) => fault.name(),
            Self::Mono(fault) => fault.name(),
            Self::Const(fault) => fault.name(),
            Self::Build(fault) => fault.name(),
            Self::Move(fault) => fault.name(),
        }
    }

    pub fn span(&self) -> &Span {
        match self {
            Self::Driver(fault) => &fault.span,
            Self::Parse(fault) => &fault.span,
            Self::Collect(fault) => &fault.span,
            Self::Resolve(fault) => &fault.span,
            Self::Lower(fault) => &fault.span,
            Self::Type(fault) => &fault.span,
            Self::Layout(fault) => &fault.span,
            Self::Mono(fault) => &fault.span,
            Self::Const(fault) => &fault.span,
            Self::Build(fault) => &fault.span,
            Self::Move(fault) => &fault.span,
        }
    }

    /// Changes what the fault and its labels mark.
    pub(crate) fn for_each_span(&mut self, mut change: impl FnMut(&mut Span)) {
        let (span, details) = match self {
            Self::Driver(fault) => (&mut fault.span, &mut fault.details),
            Self::Parse(fault) => (&mut fault.span, &mut fault.details),
            Self::Collect(fault) => (&mut fault.span, &mut fault.details),
            Self::Resolve(fault) => (&mut fault.span, &mut fault.details),
            Self::Lower(fault) => (&mut fault.span, &mut fault.details),
            Self::Type(fault) => (&mut fault.span, &mut fault.details),
            Self::Layout(fault) => (&mut fault.span, &mut fault.details),
            Self::Mono(fault) => (&mut fault.span, &mut fault.details),
            Self::Const(fault) => (&mut fault.span, &mut fault.details),
            Self::Build(fault) => (&mut fault.span, &mut fault.details),
            Self::Move(fault) => (&mut fault.span, &mut fault.details),
        };
        change(span);
        details.label_spans_mut().for_each(change);
    }

    /// The message of the fault without its position.
    /// What the fault says besides its message: labels, notes and fixes.
    pub fn details(&self) -> &Details {
        match self {
            Self::Driver(fault) => &fault.details,
            Self::Parse(fault) => &fault.details,
            Self::Collect(fault) => &fault.details,
            Self::Resolve(fault) => &fault.details,
            Self::Lower(fault) => &fault.details,
            Self::Type(fault) => &fault.details,
            Self::Layout(fault) => &fault.details,
            Self::Mono(fault) => &fault.details,
            Self::Const(fault) => &fault.details,
            Self::Build(fault) => &fault.details,
            Self::Move(fault) => &fault.details,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Driver(fault) => fault.kind.to_string(),
            Self::Parse(fault) => fault.kind.to_string(),
            Self::Collect(fault) => fault.kind.to_string(),
            Self::Resolve(fault) => fault.kind.to_string(),
            Self::Lower(fault) => fault.kind.to_string(),
            Self::Type(fault) => fault.kind.to_string(),
            Self::Layout(fault) => fault.kind.to_string(),
            Self::Mono(fault) => fault.kind.to_string(),
            Self::Const(fault) => fault.kind.to_string(),
            Self::Build(fault) => fault.kind.to_string(),
            Self::Move(fault) => fault.kind.to_string(),
        }
    }

    /// The fault as it is shown to the user, with the file and the line when the span has them.
    pub fn display(&self, files: &utils::span::SourceMap, mode: DisplayErrorMode) -> String {
        match self {
            Self::Driver(fault) => fault.to_display(files, mode).to_string(),
            Self::Parse(fault) => fault.to_display(files, mode).to_string(),
            Self::Collect(fault) => fault.to_display(files, mode).to_string(),
            Self::Resolve(fault) => fault.to_display(files, mode).to_string(),
            Self::Lower(fault) => fault.to_display(files, mode).to_string(),
            Self::Type(fault) => fault.to_display(files, mode).to_string(),
            Self::Layout(fault) => fault.to_display(files, mode).to_string(),
            Self::Mono(fault) => fault.to_display(files, mode).to_string(),
            Self::Const(fault) => fault.to_display(files, mode).to_string(),
            Self::Build(fault) => fault.to_display(files, mode).to_string(),
            Self::Move(fault) => fault.to_display(files, mode).to_string(),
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

impl From<lowering::LowerFault> for CompileFault {
    fn from(fault: lowering::LowerFault) -> Self {
        Self::Lower(fault)
    }
}

impl From<typeck::TypeFault> for CompileFault {
    fn from(fault: typeck::TypeFault) -> Self {
        Self::Type(fault)
    }
}

impl From<layout::LayoutFault> for CompileFault {
    fn from(fault: layout::LayoutFault) -> Self {
        Self::Layout(fault)
    }
}

impl From<builder::BuildFault> for CompileFault {
    fn from(fault: builder::BuildFault) -> Self {
        Self::Build(fault)
    }
}

impl From<borrowck::MoveFault> for CompileFault {
    fn from(fault: borrowck::MoveFault) -> Self {
        Self::Move(fault)
    }
}

impl From<mono::MonoFault> for CompileFault {
    fn from(fault: mono::MonoFault) -> Self {
        Self::Mono(fault)
    }
}

impl From<ConstFault> for CompileFault {
    fn from(fault: ConstFault) -> Self {
        Self::Const(fault)
    }
}

impl From<PathError> for CompileFault {
    fn from(error: PathError) -> Self {
        DriverFault::new_empty_span(DriverFaultKind::Io(error)).into()
    }
}

/// A token fault of a printout that lexes a file again: it is a fault of the parse stage like the others.
impl From<tokenizer::error::TokenFault> for CompileFault {
    fn from(fault: tokenizer::error::TokenFault) -> Self {
        Self::Parse(fault.into())
    }
}

impl From<ast::Error> for CompileFault {
    fn from(error: ast::Error) -> Self {
        DriverFault::new_empty_span(DriverFaultKind::Internal(error.to_string().into())).into()
    }
}

impl From<parser::Fault> for CompileFault {
    fn from(fault: parser::Fault) -> Self {
        Self::Parse(fault)
    }
}
