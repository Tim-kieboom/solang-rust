mod compile;
mod discover;
mod file_system;
mod memory;
mod parse;
mod resolve;
mod snapshot;
mod standard;
mod temporary;

pub(crate) use temporary::TemporaryCrate;
mod lower;
mod lower_items;
mod lower_nested;
mod lower_printout;
mod type_spans;
mod typeck_bodies;
mod typeck_calls;
mod typeck_items;
