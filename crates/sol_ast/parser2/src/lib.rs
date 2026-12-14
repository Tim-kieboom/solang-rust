#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::todo, clippy::unreachable)
)]

mod classify;
mod diagnositics;
mod expect;
mod limits;
mod list;
mod pattern;
mod recover;
#[cfg(test)]
mod testing;
mod ty;

pub use classify::{StatementStart, generic_args_follow, statement_start};
pub use diagnositics::{Abort, AbortResult, Diagnostics, Report};
pub use limits::{Depth, MAX_DEPTH, Progress};
pub use list::{HasCursor, list};
pub use recover::{Scope, recover_item, recover_list, recover_statement};
pub use expect::{expect_ident, expect_symbol, expected, fault_here};
pub use pattern::{binding_pattern, declare_pattern, modifier};
pub use ty::{starts_type, ty};
