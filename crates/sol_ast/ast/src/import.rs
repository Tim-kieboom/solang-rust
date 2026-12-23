use tokenizer::token::Ident;

use crate::{Attribute, Visibility};
use utils::{collections::array::Arr, span::Span};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Import {
    /// `#[if(test)] import ..` (GRAMMAR 5.11): the attributes and docs in front of it. An `import (..)` with
    /// several paths is several imports, and each carries them.
    pub attributes: Arr<Attribute>,
    /// `pub import ..` re-exports the path: who can see it through this package.
    pub visibility: Visibility,
    pub root: ImportRoot,
    pub segments: Arr<Ident>,
    pub target: ImportTarget,
    pub alias: Option<Ident>,
    pub span: Span,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum ImportRoot {
    /// `import crate.net`
    Crate,
    /// `import .net`  (up is always 0 for now but later `import ./.net` is 1)
    Local { up: usize },
    /// `import ext.net` (first segment is the crate name)
    External(Ident),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ImportItem {
    pub name: Ident,
    pub alias: Option<Ident>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum ImportTarget {
    // import crate.net.*
    Glob,
    // import crate.net.{this, a, b [as c]}
    Items {
        items: Arr<ImportItem>,
        this: bool,
    },
    /// import crate.net.name [as n]
    Package {
        name: Ident,
    },
}
