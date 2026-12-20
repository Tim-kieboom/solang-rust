use ast::CrateId;
use collect::{DefId, PackageIndex};

/// What a name means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Res {
    /// A whole crate: `crate`, `extern.std`.
    Crate(CrateId),
    /// A package (a folder) of a crate: `crate.shapes`.
    Package {
        krate: CrateId,
        package: PackageIndex,
    },
    /// An item or a member (a variant, a method) of a crate.
    Definition(DefId),
}
