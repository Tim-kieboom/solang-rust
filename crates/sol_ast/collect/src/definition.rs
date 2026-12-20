use std::fmt::Display;

use ast::{CrateId, Visibility};
use utils::{
    collections::shared_str::SharedStr,
    span::{FileId, Span},
};

use crate::{DefPath, PackageIndex, Viewer};

/// Names live in one of two namespaces, so a `struct Point` and a `Point` function do not clash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Namespace {
    Type,
    Value,
}

impl Display for Namespace {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Type => "type",
            Self::Value => "value",
        })
    }
}

/// The identity of a definition: the crate it is in and its index in the [`DefMap`](crate::DefMap) of that crate.
///
/// The index is assigned in a fixed order (files sorted, items in source order), so it is the same on every run
/// over the same input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DefId {
    pub krate: CrateId,
    pub index: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DefKind {
    // items of a package, in the type namespace
    Struct,
    Union,
    Enum,
    Trait,
    TypeAlias,
    // items of a package, in the value namespace
    Function,
    Constant,
    Global,
    // members: they belong to another definition and are in no namespace
    Method,
    /// `Type::This.(x int)`: a cast of a type (GRAMMAR 2.4).
    Cast,
    TraitMethod,
    AssociatedType,
    Field,
    Variant,
    /// An `impl` block. It has no name and is in no namespace; the [`DefMap`](crate::DefMap) lists them apart.
    Impl,
}

impl DefKind {
    /// The name the printer writes.
    pub fn name(self) -> &'static str {
        match self {
            Self::Struct => "struct",
            Self::Union => "union",
            Self::Enum => "enum",
            Self::Trait => "trait",
            Self::TypeAlias => "type_alias",
            Self::Function => "function",
            Self::Constant => "constant",
            Self::Global => "global",
            Self::Method => "method",
            Self::Cast => "cast",
            Self::TraitMethod => "trait_method",
            Self::AssociatedType => "associated_type",
            Self::Field => "field",
            Self::Variant => "variant",
            Self::Impl => "impl",
        }
    }

    /// The namespace of an item of a package; `None` for members and impl blocks.
    pub fn namespace(self) -> Option<Namespace> {
        match self {
            Self::Struct | Self::Union | Self::Enum | Self::Trait | Self::TypeAlias => {
                Some(Namespace::Type)
            }
            Self::Function | Self::Constant | Self::Global => Some(Namespace::Value),
            Self::Method
            | Self::Cast
            | Self::TraitMethod
            | Self::AssociatedType
            | Self::Field
            | Self::Variant
            | Self::Impl => None,
        }
    }

    pub fn is_item(self) -> bool {
        self.namespace().is_some()
    }

    pub fn is_member(self) -> bool {
        !self.is_item() && self != Self::Impl
    }
}

/// What the parser's tree says about a definition, before it has an id.
#[derive(Debug, Clone)]
pub struct NewDefinition {
    pub kind: DefKind,
    /// Empty for an impl block.
    pub name: SharedStr,
    pub visibility: Visibility,
    pub package: PackageIndex,
    pub file: FileId,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Definition {
    pub id: DefId,
    pub kind: DefKind,
    pub name: SharedStr,
    pub visibility: Visibility,
    pub package: PackageIndex,
    pub file: FileId,
    pub span: Span,
    /// The definition a member belongs to (the struct of a field, the trait of a trait method).
    pub parent: Option<DefId>,
    pub path: DefPath,
}

impl Definition {
    /// Visibility is per file: no modifier means the file, `pub(this)` the package, `pub(crate)` the crate and
    /// `pub` everyone (GRAMMAR 2). Package indexes and file ids only mean something inside one crate, so a viewer
    /// of another crate sees `pub` items only.
    pub fn is_visible_to(&self, viewer: &Viewer) -> bool {
        let same_crate = self.id.krate == viewer.krate;
        match self.visibility {
            Visibility::Private => {
                same_crate && self.package == viewer.package && self.file == viewer.file
            }
            Visibility::PubThis => same_crate && self.package == viewer.package,
            Visibility::PubCrate => same_crate,
            Visibility::Pub => true,
        }
    }
}
