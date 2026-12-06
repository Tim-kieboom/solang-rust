use tokenizer::token::Ident;
use utils::{
    collections::array::Arr,
    impl_sol_ids,
    span::{FileId, Span},
};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Import {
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
pub enum ImportTarget {
    /// no `.this`: the last segment names an item. The resolver reports an error
    /// if no such item exists (there is no fallback to a package of the same name)
    Item,
    /// path ended with `.this`: the last segment names the package itself
    Package,
}
