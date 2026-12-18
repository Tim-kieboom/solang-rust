//! Lifetimes (GRAMMAR 3.1) and loop labels (5.17): both are the `'name` token.

use tokenizer::token::Ident;
use utils::collections::array::Arr;

/// `'a`, `'_` or `'static`: the name is written without the quote.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lifetime {
    pub name: Ident,
}

impl Lifetime {
    pub const STATIC: &'static str = "static";
    pub const ANONYMOUS: &'static str = "_";

    pub fn new(name: Ident) -> Self {
        Self { name }
    }

    /// `'static`: needs no declaration.
    pub fn is_static(&self) -> bool {
        self.name.as_str() == Self::STATIC
    }

    /// `'_`: the elided lifetime, never declared.
    pub fn is_anonymous(&self) -> bool {
        self.name.as_str() == Self::ANONYMOUS
    }
}

/// One entry of the lifetime part of a generic parameter list: `'a` or `'b: 'a`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LifetimeParameter {
    pub lifetime: Lifetime,
    /// `'b: 'a + 'c`: the lifetimes that `lifetime` outlives.
    pub outlives: Arr<Lifetime>,
}

impl LifetimeParameter {
    pub fn new(lifetime: Lifetime) -> Self {
        Self {
            lifetime,
            outlives: Arr::new(),
        }
    }
}
