//! The seed of the hashes of `Map` and `Set`, as `runtime/hash.c` of the backend gives it.

use std::{
    hash::{BuildHasher, RandomState},
    sync::OnceLock,
};

use super::World;
use crate::{RunError, Value};

/// The number of the text of `SOL_HASH_SEED`, or one drawn once for the process.
pub(super) fn hash_seed(_: &mut World<'_>, _: &[Value]) -> Result<Value, RunError> {
    static SEED: OnceLock<u64> = OnceLock::new();
    let seed = SEED.get_or_init(|| match std::env::var_os("SOL_HASH_SEED") {
        Some(text) => number_of(text.as_encoded_bytes()),
        // the keys of a `RandomState` come from the operating system
        None => RandomState::new().hash_one(0u8),
    });
    Ok(Value::Uint((*seed).into()))
}

/// FNV-1a, so that any text is a seed.
fn number_of(text: &[u8]) -> u64 {
    text.iter().fold(0xcbf2_9ce4_8422_2325, |state, &byte| {
        (state ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}
