//! The faults of ownership.
#[cfg(debug_assertions)]
use faults::Backtrace;
use faults::{Details, FaultMode, Faultable};
use thiserror::Error;
use utils::{define_tagged_enum, span::Span};

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, Error)]
    pub enum MoveFaultKind => MoveFaultTag {
        // `name` is that of the variable, when what is meant is one or a part of one
        #[error("{} was moved and is used again", named(name.as_deref()))]
        UseAfterMove { name: Option<Box<str>> },
        #[error("{} moves out of what it captures, so it can be called once", named(name.as_deref()))]
        CalledTwice { name: Option<Box<str>> },
        #[error("{} is of a `Drop` type, which is not taken apart: borrow the part, or `.copy` it", named(name.as_deref()))]
        MoveOutOfDrop { name: Option<Box<str>> },
        #[error("{} is behind a reference, so it cannot be moved out of it", named(name.as_deref()))]
        MoveOutOfBorrow { name: Option<Box<str>> },
        #[error(
            "{} is at odds with a borrow that is still in use: a `&mut` is alone, and what is borrowed is not changed",
            named(name.as_deref())
        )]
        BorrowConflict { name: Option<Box<str>> },
        #[error("{} is moved while it is borrowed", named(name.as_deref()))]
        MoveWhileBorrowed { name: Option<Box<str>> },
        #[error("{} is referred to for longer than it lives", named(name.as_deref()))]
        BorrowOutlivesValue { name: Option<Box<str>> },
        #[error("the lifetimes do not fit: {} is not said to live as long as is needed", named(name.as_deref()))]
        LifetimeMismatch { name: Option<Box<str>> },
    }
}

fn named(name: Option<&str>) -> String {
    name.map_or_else(|| "a value".into(), |name| format!("`{name}`"))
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
