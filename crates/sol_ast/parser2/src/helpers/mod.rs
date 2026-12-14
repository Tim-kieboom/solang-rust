//! Parser helpers: token-level machinery that does not depend on the parser's own state.
//! Everything public is re-exported from the crate root.

mod classify;
mod diagnositics;
mod expect;
mod expression;
mod limits;
mod list;
mod pattern;
mod recover;
#[cfg(test)]
mod testing;
mod ty;

pub use classify::{StatementStart, generic_args_follow, statement_start};
pub use diagnositics::{Abort, AbortResult, Diagnostics, Report};
pub use expect::{expect_ident, expect_symbol, expected, fault_here};
pub use expression::{
    ExpressionHost, assign_operator, binary, binary_operator, call_args, expression, postfix,
    starts_expression, unary,
};
pub use limits::{Depth, MAX_DEPTH, Progress};
pub use list::{HasCursor, list};
pub use pattern::{binding_pattern, declare_pattern, modifier};
pub use recover::{Scope, recover_item, recover_list, recover_statement};
pub use ty::{starts_type, ty};
