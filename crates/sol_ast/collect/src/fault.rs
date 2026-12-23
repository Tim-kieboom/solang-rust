use thiserror::Error;
use utils::define_tagged_enum;
use utils::{
    fault::{Backtrace, FaultMode, Faultable},
    span::Span,
};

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
        #[error(
            "the {namespace} `{name}` is defined twice in this package (first at {first}); both can be seen from one file"
        )]
        DuplicateItem {
            name: Box<str>,
            namespace: Namespace,
            first: Span,
        },
        #[error(
            "`{name}` is a package of this package and also an {declared}: a name is a package or an item, never both"
        )]
        PackageItemClash {
            name: Box<str>,
            declared: ClashingDeclaration,
        },
    }
}

#[derive(Debug, Clone)]
pub struct CollectFault {
    pub span: Span,
    pub kind: CollectFaultKind,
    pub mode: FaultMode,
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

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }

    fn new_fault(kind: CollectFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}
