//! Machinery that knows no grammar: errors and the `Abort` channel, the delimited-list helper, recovery,
//! recursion / progress guards, and the lookahead that classifies what a statement starts with.

mod classify;
mod diagnostics;
mod expect;
mod limits;
mod list;
mod recover;
#[cfg(test)]
mod tests;

pub use classify::{StatementStart, generic_args_follow, statement_start};
pub use diagnostics::{Abort, AbortResult, Diagnostics, Report};
pub use expect::{expect_ident, expect_symbol, expected, fault_here};
pub use limits::{Depth, MAX_DEPTH, Progress};
pub use list::{HasCursor, list};
pub use recover::{Scope, recover_item, recover_list, recover_statement};
