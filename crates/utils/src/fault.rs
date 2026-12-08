use crate::span::Span;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Fault<T> {
    pub mode: FaultMode,
    pub kind: T,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FaultMode {
    Warning,
    Error,
    Note,
}
