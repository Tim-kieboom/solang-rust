#[cfg(debug_assertions)]
use faults::Backtrace;
use faults::{Details, FaultMode, Faultable};
use thiserror::Error;
use utils::define_tagged_enum;
use utils::span::Span;

use std::fmt::Display;

use crate::Namespace;

/// What shares its name with a package in a [`CollectFaultKind::PackageItemClash`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClashingDeclaration {
    Item,
    ImportBinding,
}

impl Display for ClashingDeclaration {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Item => "item",
            Self::ImportBinding => "import binding",
        })
    }
}

define_tagged_enum! {
    #[derive(Debug, Clone, Error)]
    pub enum CollectFaultKind => CollectFaultTag {
        #[error("the {} `{name}` is defined twice{}", what(*namespace), scope(*namespace))]
        DuplicateItem {
            name: Box<str>,
            /// `None` for a member (a field, a variant, a method, ..): it has no namespace, its owner is the scope.
            namespace: Option<Namespace>,
            first: Span,
        },
        #[error(
            "`{name}` is a package of this package and also an {declared}: a name is a package or an item, never both"
        )]
        PackageItemClash {
            name: Box<str>,
            declared: ClashingDeclaration,
        },
        /// The builder was asked for something its own bookkeeping cannot have: a parent that is not a definition of
        /// this map. The walk never does that, so this is a bug in the caller, shown instead of a panic.
        #[error("internal error in collect: {0}")]
        Internal(Box<str>),
    }
}

fn what(namespace: Option<Namespace>) -> String {
    match namespace {
        Some(namespace) => namespace.to_string(),
        None => "member".to_string(),
    }
}

fn scope(namespace: Option<Namespace>) -> &'static str {
    match namespace {
        Some(_) => " in this package; both can be seen from one file",
        None => " for this owner",
    }
}

#[derive(Debug, Clone)]
pub struct CollectFault {
    pub span: Span,
    pub kind: CollectFaultKind,
    pub mode: FaultMode,
    pub details: Details,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<CollectFaultKind> for CollectFault {
    fn kind(&self) -> &CollectFaultKind {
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

    fn new_fault(kind: CollectFaultKind, span: Span, mode: FaultMode) -> Self {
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
