// `Fault` carries a span, a kind and a debug backtrace: boxing it would touch every `?` of the parser, and the error path is cold.
#![allow(clippy::result_large_err)]
mod attribute;
mod declaration;
mod error;
mod expression;
mod import;
mod language;
mod lifetime;
mod mol_type;
mod statement;
pub mod visualize;
use std::{path::Path, sync::Arc};

pub use crate::attribute::*;
pub use crate::declaration::*;
pub use crate::error::*;
pub use crate::expression::*;
pub use crate::import::*;
pub use crate::language::*;
pub use crate::lifetime::*;
pub use crate::mol_type::*;
pub use crate::statement::*;

use utils::define_str_enum;
use utils::fault::Faultable;
use utils::ids::IdAlloc;
use utils::{
    collections::{array::Arr, id_arena::IdArena, shared_str::SharedStr},
    impl_sol_ids,
    span::{FileId, Span},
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
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Crate {
    pub id: CrateId,
    pub root: PackageId,
    pub files: IdArena<FileId, Arc<Path>>,
    pub packages: IdArena<PackageId, Package>,

    pub expressions: IdArena<ExpressionId, Expression>,
    pub statements: IdArena<StatementId, Statement>,
    pub functions: IdArena<FunctionId, Function>,
    pub types: IdArena<TypeNodeId, TypeNode>,
    pub bodies: IdArena<BodyId, Body>,

    pub faults: Vec<Fault>,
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

impl<T> Spanned<T> {
    pub fn new(value: T, span: Span) -> Self {
        Self { kind: value, span }
    }
}

impl Crate {
    pub fn new(id: CrateId) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }

    /// Registers a file of the crate. `full_path` is the path the diagnostics show, already canonical (see
    /// the compiler's `FileSystem`); the file is not touched.
    pub fn insert_file(&mut self, full_path: impl Into<std::path::PathBuf>) -> FileId {
        self.files.alloc(full_path.into().into())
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

        this.packages.force_get_mut(id).id = id;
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

    #[inline]
    pub fn root(&self) -> CrateId {
        self.root
    }

    #[inline]
    pub fn add_crate(&mut self, krate: impl FnOnce(CrateId) -> Crate) -> CrateId {
        self.crates.alloc_new(krate)
    }
}
