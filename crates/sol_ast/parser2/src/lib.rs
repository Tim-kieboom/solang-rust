#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::todo, clippy::unreachable)
)]

mod classify;
mod diagnositics;
mod limits;
mod list;
mod recover;

pub use classify::{StatementStart, generic_args_follow, statement_start};
pub use diagnositics::{Abort, AbortResult, Diagnostics, Report};
pub use limits::{Depth, MAX_DEPTH, Progress};
pub use list::{HasCursor, list};
pub use recover::{Scope, recover_item, recover_list, recover_statement};
