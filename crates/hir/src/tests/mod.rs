mod body;
mod path;
mod store;

use std::path::Path;

use ast::{AstContext, CrateId, Mutable, Visibility};
use collect::{DefId, DefMapBuilder, ItemKind, NewDefinition};
use utils::{
    collections::shared_str::{SharedStr, SharedStrFactory},
    span::{FileId, Span},
};
use vocab::Ident;

/// A crate with two functions, `first` and `second`, to own bodies.
pub(crate) struct Owners {
    pub(crate) krate: CrateId,
    pub(crate) first: DefId,
    pub(crate) second: DefId,
}

pub(crate) fn owners() -> Owners {
    let krate = AstContext::new().root();
    let mut builder = DefMapBuilder::new(krate, SharedStr::new("app"));
    let package = builder.package(Path::new("src"));
    let mut define = |name: &str| {
        builder.define(NewDefinition {
            kind: ItemKind::Function,
            name: SharedStr::new(name),
            visibility: Visibility::Private,
            package,
            file: FileId::ERROR,
            span: span(),
        })
    };
    let first = define("first");
    let second = define("second");
    Owners {
        krate,
        first,
        second,
    }
}

pub(crate) fn span() -> Span {
    Span::new_error()
}

pub(crate) fn ident(name: &str) -> Ident {
    Ident::new(&mut SharedStrFactory::new(), name, span())
}

pub(crate) const IMMUTABLE: Mutable = Mutable::Immut;
