#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::todo, clippy::unreachable)
)]

mod file;
mod helpers;
mod primary;

pub use file::{FileParser, parse_file};
pub use helpers::*;
