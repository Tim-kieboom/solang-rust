//! Machinery that knows no grammar: errors and the `Abort` channel, the delimited-list helper, recovery,
//! recursion / progress guards, and the lookahead that classifies what a statement starts with.

mod classify;
mod diagnostics;
mod expect;
mod limits;
mod list;
mod names;
mod recover;
#[cfg(test)]
mod tests;

pub(crate) use classify::{StatementStart, generic_args_follow, statement_start};
#[cfg(test)]
pub(crate) use diagnostics::Diagnostics;
pub(crate) use diagnostics::{Abort, AbortResult, Report};
pub(crate) use expect::{expect_ident, expect_symbol, expected, fault_at, fault_here};
pub(crate) use limits::{Depth, Progress};
pub(crate) use list::{HasCursor, list};
pub(crate) use names::{cast_starts_at, is_discard, is_super, is_this_type};
pub(crate) use recover::{Scope, recover_item, recover_list, recover_statement};
