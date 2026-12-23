pub mod collections;
pub mod colors;
pub mod error;
pub mod fault;
pub mod ids;
pub mod source;
pub mod span;
pub mod visualize;

#[cfg(test)]
mod fault_tests;
#[cfg(test)]
mod span_tests;
#[cfg(test)]
mod tests;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct Precedence(u8);
impl Precedence {
    /// The minimum precedence level.
    pub const MIN: Self = Self(0);
    /// Represents no operator (hard break).
    pub const NONE: Self = Self(u8::MAX);

    pub const fn new(value: u8) -> Self {
        Self(value)
    }

    pub const fn increment(self) -> Self {
        Self(self.0 + 1)
    }

    pub const fn is_none(self) -> bool {
        self.0 == Self::NONE.as_u8()
    }

    pub const fn as_u8(&self) -> u8 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LoopState {
    None,
    Break,
    Continue,
}
