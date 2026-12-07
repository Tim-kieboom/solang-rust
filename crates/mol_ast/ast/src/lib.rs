mod error;
mod expression;
mod import;
mod mol_type;
mod statement;
use std::{path::Path, sync::Arc};

pub use crate::error::*;
pub use crate::expression::*;
pub use crate::import::*;
pub use crate::mol_type::*;
pub use crate::statement::*;

use utils::{
    collections::{array::Arr, id_arena::IdArena, shared_str::SharedStr},
    impl_sol_ids,
    span::{FileId, Span},
};

impl_sol_ids!(PackageId, CrateId);
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Spanned<T> {
    pub kind: T,
    pub span: Span,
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

    pub faults: Vec<AstFault>,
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
    pub imports: Arr<Import>,
    pub items: Arr<StatementId>,
}

impl Crate {
    pub fn new(id: CrateId, root: PackageId) -> Self {
        Self {
            id,
            root,
            files: IdArena::default(),
            packages: IdArena::default(),
            expressions: IdArena::default(),
            statements: IdArena::default(),
            functions: IdArena::default(),
            types: IdArena::default(),
            bodies: IdArena::default(),
            faults: vec![],
        }
    }

    pub fn insert_file(&mut self, path: impl AsRef<Path>) -> AstResult<FileId> {
        let full_path = path
            .as_ref()
            .canonicalize()
            .map_err(|err| AstFaultKind::FailedToCanonize(err.to_string().into_boxed_str()))
            .map_err(|err| AstFault::new_error(err, Span::new_error()))?;

        Ok(self.files.alloc(full_path.into()))
    }
}
