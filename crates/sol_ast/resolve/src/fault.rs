#[cfg(debug_assertions)]
use faults::Backtrace;
use faults::{Details, FaultMode, Faultable};
use thiserror::Error;
use utils::define_tagged_enum;
use utils::span::Span;

use crate::AddCrateError;

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, Error)]
    pub enum ResolveFaultKind => ResolveFaultTag {
        #[error("{0}")]
        AddCrate(AddCrateError),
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
        #[error("`{name}` is not defined here and no import or the prelude brings it in")]
        UnknownName { name: Box<str> },
        #[error("`{name}` is brought in by more than one glob import: import the one you mean by name")]
        AmbiguousName { name: Box<str> },
        #[error(
            "a method of `{receiver}` is not this crate's to add: make it `pub(crate)` or private, or define it in the crate of `{receiver}`"
        )]
        OrphanMethod { receiver: Box<str> },
        #[error(
            "only `std` writes a method block with generics in front: write a trait and `impl` it for the type"
        )]
        ForeignInherent,
        #[error("a bare parameter heads only an `impl`: no crate gives every type a method of its own")]
        BlanketInherent,
        #[error("there is no type `{name}` here to add this method to: import it")]
        UnresolvedType {
            name: Box<str>,
            /// where the type is written: the methods of one block share it
            receiver: Box<Span>,
        },
        #[error(
            "`{name}` is also a method of `{receiver}` in the standard library: this one is used here, rename it if you did not mean to replace the standard one"
        )]
        ShadowsStandardMethod { receiver: Box<str>, name: Box<str> },
        /// A member of a type that is written in another package of its crate, with the name of one it has already
        /// (O147: `DuplicateItem` covers members; collect checks the ones of one package).
        #[error("`{name}` is already a member of this type")]
        DuplicateItem { name: Box<str>, first: Box<Span> },
        #[error("importing `{name}` leads back to this import without ever reaching a declaration")]
        ImportCycle { name: Box<str> },
    }
}

#[derive(Debug, Clone)]
pub struct ResolveFault {
    pub span: Span,
    pub kind: ResolveFaultKind,
    pub mode: FaultMode,
    pub details: Details,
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

    fn new_fault(kind: ResolveFaultKind, span: Span, mode: FaultMode) -> Self {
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
