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
    pub(crate) krate: CrateId,
    pub(crate) index: u32,
    /// set for a function declared inside a body of the definition at `index`: the number of its body there
    pub(crate) body: Option<u32>,
}

impl DefId {
    /// The function declared inside a body of `owner` whose own body has the number `body`. Collect does not
    /// read bodies, so [`DefMap::define_nested`](crate::DefMap::define_nested) says what it is called.
    pub fn nested(owner: DefId, body: u32) -> DefId {
        DefId {
            body: Some(body),
            ..owner
        }
    }

    /// An id that no definition of `krate` has, for where there is nothing to name.
    pub fn none(krate: CrateId) -> DefId {
        DefId {
            krate,
            index: u32::MAX,
            body: None,
        }
    }

    /// The number that [`DefId::nested`] was given.
    pub fn body_number(&self) -> Option<u32> {
        self.body
    }

    pub fn is_nested(&self) -> bool {
        self.body.is_some()
    }

    pub fn krate(&self) -> CrateId {
        self.krate
    }

    /// The place of the definition in the order the builder was given them.
    pub fn index(&self) -> u32 {
        self.index
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DefKind {
    // items of a package, in the type namespace
    Struct,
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
    /// A method of an `impl` block. Its name belongs to the trait, so it is in no namespace and no type
    /// claims it.
    ImplMethod,
    /// An `impl` block. It has no name and is in no namespace; the [`DefMap`](crate::DefMap) lists them apart.
    Impl,
}

impl DefKind {
    /// The name the printer writes.
    pub fn name(self) -> &'static str {
        match self {
            Self::Struct => "struct",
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
            Self::ImplMethod => "impl_method",
            Self::Impl => "impl",
        }
    }

    /// The namespace of an item of a package; `None` for members and impl blocks.
    pub fn namespace(self) -> Option<Namespace> {
        match self {
            Self::Struct | Self::Enum | Self::Trait | Self::TypeAlias => Some(Namespace::Type),
            Self::Function | Self::Constant | Self::Global => Some(Namespace::Value),
            Self::Method
            | Self::Cast
            | Self::TraitMethod
            | Self::AssociatedType
            | Self::Field
            | Self::Variant
            | Self::ImplMethod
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

/// The kinds of definition that stand in a package, in the type or the value namespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    Struct,
    Enum,
    Trait,
    TypeAlias,
    Function,
    Constant,
    Global,
}

impl ItemKind {
    pub fn namespace(self) -> Namespace {
        match self {
            Self::Struct | Self::Enum | Self::Trait | Self::TypeAlias => Namespace::Type,
            Self::Function | Self::Constant | Self::Global => Namespace::Value,
        }
    }
}

impl From<ItemKind> for DefKind {
    fn from(kind: ItemKind) -> Self {
        match kind {
            ItemKind::Struct => Self::Struct,
            ItemKind::Enum => Self::Enum,
            ItemKind::Trait => Self::Trait,
            ItemKind::TypeAlias => Self::TypeAlias,
            ItemKind::Function => Self::Function,
            ItemKind::Constant => Self::Constant,
            ItemKind::Global => Self::Global,
        }
    }
}

/// The kinds of definition that belong to another definition and are in no namespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberKind {
    Method,
    /// `Type::This.(x int)`: a cast of a type (GRAMMAR 2.4).
    Cast,
    TraitMethod,
    AssociatedType,
    Field,
    Variant,
    /// A method of an `impl` block.
    ImplMethod,
}

impl From<MemberKind> for DefKind {
    fn from(kind: MemberKind) -> Self {
        match kind {
            MemberKind::Method => Self::Method,
            MemberKind::Cast => Self::Cast,
            MemberKind::TraitMethod => Self::TraitMethod,
            MemberKind::AssociatedType => Self::AssociatedType,
            MemberKind::Field => Self::Field,
            MemberKind::Variant => Self::Variant,
            MemberKind::ImplMethod => Self::ImplMethod,
        }
    }
}

/// What the parser's tree says about a definition, before it has an id. `K` is the kind the builder method wants:
/// [`ItemKind`], [`MemberKind`], or `()` where the method fixes the kind itself (an alias, an impl block).
#[derive(Debug, Clone)]
pub struct NewDefinition<K = DefKind> {
    pub kind: K,
    /// Empty for an impl block.
    pub name: SharedStr,
    pub visibility: Visibility,
    pub package: PackageIndex,
    pub file: FileId,
    pub span: Span,
}

impl<K> NewDefinition<K> {
    /// The same definition with another kind.
    pub fn with_kind<L>(self, kind: L) -> NewDefinition<L> {
        NewDefinition {
            kind,
            name: self.name,
            visibility: self.visibility,
            package: self.package,
            file: self.file,
            span: self.span,
        }
    }
}

impl NewDefinition<DefKind> {
    /// As an item, when its kind is one.
    pub fn into_item(self) -> Option<NewDefinition<ItemKind>> {
        let kind = match self.kind {
            DefKind::Struct => ItemKind::Struct,
            DefKind::Enum => ItemKind::Enum,
            DefKind::Trait => ItemKind::Trait,
            DefKind::TypeAlias => ItemKind::TypeAlias,
            DefKind::Function => ItemKind::Function,
            DefKind::Constant => ItemKind::Constant,
            DefKind::Global => ItemKind::Global,
            _ => return None,
        };
        Some(self.with_kind(kind))
    }

    /// As a member, when its kind is one.
    pub fn into_member(self) -> Option<NewDefinition<MemberKind>> {
        let kind = match self.kind {
            DefKind::Method => MemberKind::Method,
            DefKind::Cast => MemberKind::Cast,
            DefKind::TraitMethod => MemberKind::TraitMethod,
            DefKind::AssociatedType => MemberKind::AssociatedType,
            DefKind::Field => MemberKind::Field,
            DefKind::Variant => MemberKind::Variant,
            DefKind::ImplMethod => MemberKind::ImplMethod,
            _ => return None,
        };
        Some(self.with_kind(kind))
    }
}

#[derive(Debug, Clone)]
pub struct Definition {
    pub(crate) id: DefId,
    pub(crate) kind: DefKind,
    pub(crate) name: SharedStr,
    pub(crate) visibility: Visibility,
    pub(crate) package: PackageIndex,
    pub(crate) file: FileId,
    pub(crate) span: Span,
    /// The definition a member belongs to (the struct of a field, the trait of a trait method).
    pub(crate) parent: Option<DefId>,
    pub(crate) path: DefPath,
}

impl Definition {
    pub fn id(&self) -> DefId {
        self.id
    }

    pub fn kind(&self) -> DefKind {
        self.kind
    }

    pub fn name(&self) -> &SharedStr {
        &self.name
    }

    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    pub fn package(&self) -> PackageIndex {
        self.package
    }

    pub fn file(&self) -> FileId {
        self.file
    }

    pub fn span(&self) -> Span {
        self.span
    }

    /// The definition a member belongs to (the struct of a field, the trait of a trait method).
    pub fn parent(&self) -> Option<DefId> {
        self.parent
    }

    pub fn path(&self) -> &DefPath {
        &self.path
    }

    /// No modifier means the package (every file of the folder), `pub(crate)` the crate and `pub` everyone
    /// (GRAMMAR 2: there is no file level). `PubThis` is the leftover of `pub(this)` (O132) and means the package
    /// too. Package indexes only mean something inside one crate, so a viewer of another crate sees `pub` items
    /// only.
    pub fn is_visible_to(&self, viewer: &Viewer) -> bool {
        viewer.can_see(self.visibility, self.id.krate, self.package)
    }
}
