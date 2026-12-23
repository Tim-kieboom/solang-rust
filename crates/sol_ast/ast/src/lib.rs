// `Fault` carries a span, a kind and a debug backtrace: boxing it would touch every `?` of the parser, and the error path is cold.
#![allow(clippy::result_large_err)]
mod attribute;
mod declaration;
mod error;
mod expression;
mod import;
mod language;
mod lifetime;
mod node_type;
mod statement;
pub mod visualize;

pub use crate::attribute::*;
pub use crate::declaration::*;
pub use crate::error::*;
pub use crate::expression::*;
pub use crate::import::*;
pub use crate::language::*;
pub use crate::lifetime::*;
pub use crate::node_type::*;
pub use crate::statement::*;

use utils::define_str_enum;
use utils::fault::Faultable;
use utils::ids::IdAlloc;
use utils::{
    collections::{array::Arr, id_arena::IdArena, shared_str::SharedStr},
    impl_sol_ids,
    span::{FileId, SourceMap, Span},
};

impl_sol_ids!(PackageId, CrateId);
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Spanned<T> {
    pub kind: T,
    pub span: Span,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AstContext {
    root: CrateId,
    crates: IdArena<CrateId, Crate>,
    /// Every file of every crate, `std` included: a `FileId` is global (see [`SourceMap`]).
    sources: SourceMap,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Crate {
    pub(crate) id: CrateId,
    pub(crate) root: PackageId,
    /// The files of this crate, as ids into the context's [`SourceMap`].
    pub(crate) files: Vec<FileId>,
    pub(crate) packages: IdArena<PackageId, Package>,

    pub(crate) expressions: IdArena<ExpressionId, Expression>,
    pub(crate) statements: IdArena<StatementId, Statement>,
    pub(crate) functions: IdArena<FunctionId, Function>,
    pub(crate) types: IdArena<TypeNodeId, TypeNode>,
    pub(crate) bodies: IdArena<BodyId, Body>,

    pub(crate) faults: Vec<Fault>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Package {
    pub id: PackageId,
    pub crate_id: CrateId,
    pub name: SharedStr,
    pub files: Arr<File>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct File {
    pub id: FileId,
    /// `#![..]` and `//!` at the top of the file.
    pub attributes: Arr<Attribute>,
    pub imports: Arr<Import>,
    pub items: Arr<StatementId>,
}

define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum TypeModifier {
        /// is mutable
        Mut => "mut",
        /// is immutable
        Immut => "immut",
        /// is compiletime
        Comptime => "const",
    }
}
impl TypeModifier {
    pub fn to_mutable(&self) -> Mutable {
        if *self == TypeModifier::Mut {
            Mutable::Mut
        } else {
            Mutable::Immut
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Mutable {
    Mut,
    Immut,
}
impl Mutable {
    /// `Mut` when the `mut` keyword was there.
    pub fn from_keyword(present: bool) -> Self {
        if present {
            Mutable::Mut
        } else {
            Mutable::Immut
        }
    }

    pub fn is_mut(&self) -> bool {
        matches!(self, Mutable::Mut)
    }
    pub fn to_type_modifier(&self) -> TypeModifier {
        if self.is_mut() {
            TypeModifier::Mut
        } else {
            TypeModifier::Immut
        }
    }
}

/// Whether a range reaches its end: `a..b` or `a..=b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum RangeKind {
    Exclusive,
    Inclusive,
}

impl RangeKind {
    pub fn from_inclusive(inclusive: bool) -> Self {
        if inclusive {
            RangeKind::Inclusive
        } else {
            RangeKind::Exclusive
        }
    }

    pub fn is_inclusive(&self) -> bool {
        matches!(self, RangeKind::Inclusive)
    }

    /// `..` or `..=`.
    pub fn symbol(&self) -> &'static str {
        if self.is_inclusive() { "..=" } else { ".." }
    }
}

/// `async` in front of a function, a closure or a function type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Asyncness {
    Sync,
    Async,
}

impl Asyncness {
    pub fn from_keyword(present: bool) -> Self {
        if present {
            Asyncness::Async
        } else {
            Asyncness::Sync
        }
    }

    pub fn is_async(&self) -> bool {
        matches!(self, Asyncness::Async)
    }
}

/// How a closure takes what it uses: by reference, or `move`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Capture {
    Borrow,
    Move,
}

/// `task { .. }` or `task.blocking { .. }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TaskKind {
    Scoped,
    Blocking,
}

/// `spawn { .. }` or `spawn.parallel { .. }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SpawnKind {
    Concurrent,
    Parallel,
}

/// `struct Lexer&(..)`: a view type, or an ordinary one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ViewKind {
    Plain,
    View,
}

impl ViewKind {
    pub fn is_view(&self) -> bool {
        matches!(self, ViewKind::View)
    }
}

/// `type A := B` is another name for `B`, `type A := distinct B` is a type of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AliasKind {
    Alias,
    Distinct,
}

impl AliasKind {
    pub fn is_distinct(&self) -> bool {
        matches!(self, AliasKind::Distinct)
    }
}

/// `impl const Len ..`: the whole impl is compile time, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Constness {
    Runtime,
    Const,
}

/// `value.Variant{..}` matches the variant, `value->Variant{..}` maps its payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum VariantMode {
    Match,
    Map,
}

/// `invariant cond`, or `invariant.test cond` (checked only under `sol test`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum InvariantKind {
    Always,
    TestOnly,
}

/// A trailing `..` in a struct literal or a pattern: the fields that are not listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum RestMarker {
    Absent,
    Present,
}

impl RestMarker {
    pub fn from_present(present: bool) -> Self {
        if present {
            RestMarker::Present
        } else {
            RestMarker::Absent
        }
    }

    pub fn is_present(&self) -> bool {
        matches!(self, RestMarker::Present)
    }
}

/// `value is pattern` or `value is not pattern`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum IsKind {
    Is,
    IsNot,
}

impl<T> Spanned<T> {
    pub fn new(value: T, span: Span) -> Self {
        Self { kind: value, span }
    }
}

/// The parts of a [`Crate`] the parser fills while it reads a file, borrowed separately because the cursor
/// writes faults while the parser allocates nodes. This is the only way to change a crate's nodes; after
/// parsing, a crate is read through its accessors.
pub struct CrateParts<'a> {
    pub expressions: &'a mut IdArena<ExpressionId, Expression>,
    pub statements: &'a mut IdArena<StatementId, Statement>,
    pub functions: &'a mut IdArena<FunctionId, Function>,
    pub bodies: &'a mut IdArena<BodyId, Body>,
    pub faults: &'a mut Vec<Fault>,
}

impl Crate {
    pub fn id(&self) -> CrateId {
        self.id
    }

    pub fn root(&self) -> PackageId {
        self.root
    }

    pub fn files(&self) -> &[FileId] {
        &self.files
    }

    pub fn packages(&self) -> &IdArena<PackageId, Package> {
        &self.packages
    }

    pub fn expressions(&self) -> &IdArena<ExpressionId, Expression> {
        &self.expressions
    }

    pub fn statements(&self) -> &IdArena<StatementId, Statement> {
        &self.statements
    }

    pub fn functions(&self) -> &IdArena<FunctionId, Function> {
        &self.functions
    }

    pub fn types(&self) -> &IdArena<TypeNodeId, TypeNode> {
        &self.types
    }

    pub fn bodies(&self) -> &IdArena<BodyId, Body> {
        &self.bodies
    }

    pub fn faults(&self) -> &[Fault] {
        &self.faults
    }

    /// Records a fault of this crate (the driver adds the ones that are not about a token or a node).
    pub fn push_fault(&mut self, fault: Fault) {
        self.faults.push(fault);
    }

    /// Hands the faults over to the driver, which keeps them with the other stages' faults.
    pub fn take_faults(&mut self) -> Vec<Fault> {
        std::mem::take(&mut self.faults)
    }

    /// The arenas the parser fills, see [`CrateParts`].
    pub fn parts_mut(&mut self) -> CrateParts<'_> {
        CrateParts {
            expressions: &mut self.expressions,
            statements: &mut self.statements,
            functions: &mut self.functions,
            bodies: &mut self.bodies,
            faults: &mut self.faults,
        }
    }

    pub fn new(id: CrateId) -> Self {
        let mut this = Self {
            id,
            ..Self::default()
        };
        let root = this.root;
        this.packages.force_get_mut(root).crate_id = id;
        this
    }
}

impl Default for Crate {
    fn default() -> Self {
        let mut this = Self {
            id: IdAlloc::error(),
            root: IdAlloc::error(),
            files: Default::default(),
            packages: Default::default(),
            expressions: Default::default(),
            statements: Default::default(),
            functions: Default::default(),
            types: Default::default(),
            bodies: Default::default(),
            faults: Default::default(),
        };
        let id = this.packages.alloc_new(|id| Package {
            id,
            name: SharedStr::new("."),
            files: Arr::new(),
            crate_id: CrateId::ERROR,
        });

        this.root = id;
        this
    }
}

impl Default for AstContext {
    fn default() -> Self {
        Self::new()
    }
}

impl AstContext {
    pub fn new() -> Self {
        let mut this = Self {
            root: CrateId::ERROR,
            crates: IdArena::new(),
            sources: SourceMap::new(),
        };
        this.root = this.add_crate(Crate::new);
        this
    }

    #[inline]
    pub fn root_crate(&self) -> &Crate {
        self.get_crate(self.root).expect("should always have root")
    }

    #[inline]
    pub fn root_crate_mut(&mut self) -> &mut Crate {
        self.get_crate_mut(self.root)
            .expect("should always have root")
    }

    #[inline]
    pub fn get_crate(&self, id: CrateId) -> Result<&Crate> {
        self.crates
            .get(id)
            .map_err(FaultKind::from)
            .map_err(|kind| Fault::new_error(kind, Span::new_error()))
    }

    #[inline]
    pub fn get_crate_mut(&mut self, id: CrateId) -> Result<&mut Crate> {
        self.crates
            .get_mut(id)
            .map_err(FaultKind::from)
            .map_err(|kind| Fault::new_error(kind, Span::new_error()))
    }

    /// Registers a file of the crate. `full_path` is the path the diagnostics show, already canonical (see
    /// the compiler's `FileSystem`); the file is not touched. The id is unique in the whole context.
    pub fn insert_file(
        &mut self,
        krate: CrateId,
        full_path: impl Into<std::path::PathBuf>,
        text: &[u8],
    ) -> Result<FileId> {
        let id = self.sources.insert_with_text(full_path, text);
        self.get_crate_mut(krate)?.files.push(id);
        Ok(id)
    }

    /// The paths of every file of every crate, for showing faults.
    #[inline]
    pub fn sources(&self) -> &SourceMap {
        &self.sources
    }

    #[inline]
    pub fn root(&self) -> CrateId {
        self.root
    }

    #[inline]
    pub fn add_crate(&mut self, krate: impl FnOnce(CrateId) -> Crate) -> CrateId {
        self.crates.alloc_new(krate)
    }
}
