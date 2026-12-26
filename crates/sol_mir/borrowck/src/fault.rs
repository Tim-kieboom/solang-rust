//! The faults of ownership.

use faults::{Backtrace, Details, FaultMode, Faultable};
use thiserror::Error;
use utils::{define_tagged_enum, span::Span};

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, Error)]
    pub enum MoveFaultKind => MoveFaultTag {
        #[error("{name} was moved and is used again")]
        UseAfterMove { name: Box<str> },
        #[error("a value of a `Drop` type is not taken apart: borrow the part, or `.copy` it")]
        MoveOutOfDrop,
        #[error("what is behind a reference cannot be moved out of it")]
        MoveOutOfBorrow,
        #[error("this is at odds with a borrow that is still in use: a `&mut` is alone, and what is borrowed is not changed")]
        BorrowConflict,
        #[error("this is moved while it is borrowed")]
        MoveWhileBorrowed,
        #[error("this is referred to for longer than it lives")]
        BorrowOutlivesValue,
        #[error("the lifetimes do not fit: this is not said to live as long as is needed")]
        LifetimeMismatch,
    }
}

#[derive(Debug, Clone)]
pub struct MoveFault {
    pub span: Span,
    pub kind: MoveFaultKind,
    pub mode: FaultMode,
    pub details: Details,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<MoveFaultKind> for MoveFault {
    fn kind(&self) -> &MoveFaultKind {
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

    fn new_fault(kind: MoveFaultKind, span: Span, mode: FaultMode) -> Self {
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
