#[cfg(debug_assertions)]
use faults::Backtrace;
use faults::{Details, FaultMode, Faultable};
use resolve::ResolveFaultKind;
use thiserror::Error;
use utils::{define_tagged_enum, span::Span};

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, Error)]
    pub enum LowerFaultKind => LowerFaultTag {
        /// A name that is a path (an item, a package) failed to resolve.
        #[error("{0}")]
        Resolve(ResolveFaultKind),
        #[error("`{name}` is not defined here: no local, item, import or prelude name has it")]
        UnknownName { name: Box<str> },
        #[error("`{name}` is already a name in this scope")]
        ShadowedName { name: Box<str> },
        #[error("`{name}` is a variable of the enclosing function: a nested function cannot read it, use a closure")]
        LocalFromOuterFunction { name: Box<str> },
        #[error("a method or impl in a body is only for a type declared in the same block")]
        NonLocalImpl,
        #[error("`break` and `continue` need a loop around them")]
        BreakOutsideLoop,
        #[error("only `for {{ }}`, without a head, gives a value: this `break` cannot have one")]
        BreakValueWithHead,
        #[error("the body of a loop with `limit 0` never runs")]
        ZeroLimit,
        #[error("this continues the loop around the limited one, not the limited one")]
        ContinueInLimitElse,
        #[error("there is no loop or block labelled `'{name}` here")]
        UnknownLabel { name: Box<str> },
        #[error("`{what}` is not lowered to HIR yet")]
        NotYetLowered { what: Box<str> },
        #[error("compiler bug: {0}")]
        Internal(Box<str>),
    }
}

#[derive(Debug, Clone)]
pub struct LowerFault {
    pub span: Span,
    pub kind: LowerFaultKind,
    pub mode: FaultMode,
    pub details: Details,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<LowerFaultKind> for LowerFault {
    fn kind(&self) -> &LowerFaultKind {
        &self.kind
    }

    fn span(&self) -> &Span {
        &self.span
    }

    fn mode(&self) -> &FaultMode {
        &self.mode
    }

    fn name(&self) -> &'static str {
        match &self.kind {
            LowerFaultKind::Resolve(kind) => kind.name(),
            kind => kind.name(),
        }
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

    fn new_fault(kind: LowerFaultKind, span: Span, mode: FaultMode) -> Self {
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
