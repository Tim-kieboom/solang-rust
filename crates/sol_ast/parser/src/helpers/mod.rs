//! Parser helpers: token-level machinery that does not depend on the parser's own state.
//! Everything public is re-exported from the crate root.

mod classify;
mod declaration;
mod diagnositics;
mod expect;
mod expression;
mod function;
mod import;
mod item;
mod limits;
mod list;
mod match_expression;
mod pattern;
mod recover;
mod statement;
#[cfg(test)]
mod testing;
mod ty;

pub use classify::{StatementStart, generic_args_follow, statement_start};
pub use declaration::{enum_declaration, struct_declaration, trait_declaration, union_declaration};
pub use diagnositics::{Abort, AbortResult, Diagnostics, Report};
pub use expect::{expect_ident, expect_symbol, expected, fault_here};
pub use expression::{
    ExpressionHost, assign_operator, binary, binary_operator, call_args, expression, postfix,
    starts_expression, unary,
};
pub use function::{
    FunctionScope, cast_definition, function, function_modifier, generics_definition, method,
    method_block, method_block_body, parameters, visibility, visibility_restriction, where_clause,
};
pub use import::import;
pub use item::{Items, item, item_list, unsupported};
pub use limits::{Depth, MAX_DEPTH, Progress};
pub use list::{HasCursor, list};
pub use match_expression::{match_expression, match_pattern};
pub use pattern::{binding_pattern, declare_pattern, modifier};
pub use recover::{Scope, recover_item, recover_list, recover_statement};
pub use statement::{
    DeclareScope, StatementHost, arrow_body, at_statement_end, block, declare, finish_statement,
    statement, statement_list,
};
pub use ty::{starts_type, ty, type_arguments};
