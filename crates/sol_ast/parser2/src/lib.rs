//! Parser v2, see `docs/PARSER_DESIGN.md`.
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::todo, clippy::unreachable)
)]

mod diagnositics;
mod limits;

pub use diagnositics::{Abort, Diagnostics, PResult, Report};
pub use limits::{Depth, MAX_DEPTH, Progress};
