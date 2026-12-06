mod expression;
mod import;
mod mol_type;
mod statement;
pub use expression::*;
pub use import::*;
pub use mol_type::*;
pub use statement::*;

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

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Crate {
    pub id: CrateId,
    pub root: PackageId,
    pub packages: IdArena<PackageId, Package>,

    pub expressions: IdArena<ExpressionId, Expression>,
    pub statements: IdArena<StatementId, Statement>,
    pub functions: IdArena<FunctionId, Function>,
    pub types: IdArena<TypeNodeId, TypeNode>,
    pub bodies: IdArena<BodyId, Body>,
}
