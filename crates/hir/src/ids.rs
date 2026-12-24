//! The ids of the HIR. Expressions, patterns, locals and labels belong to one [`Body`](crate::Body) and are
//! only meaningful next to it; a body is named by its owner and an index (`BodyId`).

use collect::DefId;
use utils::impl_sol_ids;

impl_sol_ids!(ExpressionId, PatternId, LocalId, LabelId);

/// A body of code: a function body, a closure, a default value, a `const` initializer, an array length, an
/// enum discriminant. The owner is the definition it belongs to; the index is allocated while lowering the
/// owner, so it is the same on every run (pipeline plan, "Resolve and HIR: DECIDED").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BodyId {
    owner: DefId,
    index: u32,
}

impl BodyId {
    pub fn new(owner: DefId, index: u32) -> Self {
        Self { owner, index }
    }

    pub fn owner(&self) -> DefId {
        self.owner
    }

    pub fn index(&self) -> u32 {
        self.index
    }
}
