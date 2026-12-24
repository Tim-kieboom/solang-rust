//! Patterns. One tree for `match` arms, `is`, `:=` declarations and parameters: the AST has two pattern
//! shapes (`MatchPattern`, `DeclarePattern`), HIR has one, and a binding is a local from here on.

use ast::{Mutable, RangeKind, RestMarker};
use utils::{collections::array::Arr, span::Span};
use vocab::{Ident, Literal};

use crate::{LocalId, Path, PatternId};

#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PatternKind {
    /// `_`
    Wild,
    /// `name`, `mut name`, `n @ 1..=9`: binds the matched value to `local` (and tests `sub`, if any)
    Binding {
        local: LocalId,
        mutable: Mutable,
        sub: Option<PatternId>,
    },
    Literal(Literal),
    Range {
        start: Option<Literal>,
        end: Option<Literal>,
        kind: RangeKind,
    },
    Tuple(Arr<PatternId>),
    NamedTuple(PatternFields),
    /// `[a, ..rest, z]`: the items before the rest, the rest, the items after it. `rest` is `None` without
    /// a `..`, `Some(None)` for a bare `..` and `Some(Some(local))` for `..rest`.
    Slice {
        before: Arr<PatternId>,
        rest: Option<Option<LocalId>>,
        after: Arr<PatternId>,
    },
    Or(Arr<PatternId>),
    /// `&pattern`, `&mut pattern`
    Ref {
        mutable: Mutable,
        pattern: PatternId,
    },
    /// a variant, struct or constant: `None`, `.Some(x)`, `Shape.Rect(w:, h: 0)`, `Run(result:, ..)`.
    /// `fields` is `None` without parentheses.
    Path {
        path: Path,
        /// `.Some`: the enum is the expected type, not named
        inferred: bool,
        fields: Option<PatternFields>,
    },
    Error,
}

/// The parenthesised part of a variant, struct or named tuple pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternFields {
    pub fields: Arr<PatternField>,
    /// the trailing `..`
    pub rest: RestMarker,
}

/// `pattern` (positional), `name:` (binds `name`) or `name: pattern`. For `name:` lowering has already made
/// the binding pattern, so `pattern` is always there.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternField {
    pub name: Option<Ident>,
    pub pattern: PatternId,
}

impl Pattern {
    pub fn new(kind: PatternKind, span: Span) -> Self {
        Self { kind, span }
    }

    /// Whether every value matches: a pattern a `:=` may use without `RefutableBinding`. Variants and
    /// literals are refutable; whether a `Path` is a struct is for typeck, so it counts as refutable here.
    pub fn binds_everything(&self) -> bool {
        matches!(
            self.kind,
            PatternKind::Wild | PatternKind::Binding { sub: None, .. }
        )
    }
}
