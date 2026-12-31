//! What a name means after resolve: [`Resolution`], the [`Path`] that carries it, and the tag a node gets when
//! lowering synthesized it ([`Origin`]).

use collect::DefId;
use utils::{collections::array::Arr, span::Span};
use vocab::{Ident, InternalType};

use crate::{LocalId, Type};

/// The meaning of a resolved name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Resolution {
    /// An item or a member: function, type, constant, variant, field.
    Definition(DefId),
    /// A local, parameter or binding of the body that holds the path.
    Local(LocalId),
    /// A variable of an enclosing body, by its index in the `captures` of the closure that holds the path.
    Capture(u32),
    /// A built-in type (`int`, `str`).
    Primitive(InternalType),
    /// `This`: the type of the impl or declaration being lowered.
    ThisType,
    /// `this`: the receiver of a method.
    ThisValue,
    /// A generic parameter, by the owner of the generics and its position there.
    Generic { owner: DefId, index: u32 },
    /// A function declared inside a body, named by the id of its own body (see [`Hir::nested`](crate::Hir)).
    Nested(crate::BodyId),
    /// An item the compiler itself needs, which the prelude defines (see [`LanguageItem`]).
    Language(LanguageItem),
    /// The enum of an inferred variant (`.Some(x)`): it comes from the expected type, typeck fills it in.
    Expected,
    /// The name did not resolve; resolve already reported it.
    Error,
}

/// The prelude items that lowering refers to when it desugars. Typeck finds the `DefId` behind each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LanguageItem {
    /// `?T` is `Option<T>`
    Option,
    OptionSome,
    OptionNone,
    /// the `Result` enum and its two variants, for `?`
    Result,
    ResultOk,
    ResultErr,
    /// `IntoIterator.intoIter` and `Iterator.next`, for `for`
    IntoIterator,
    IntoIteratorIntoIter,
    IteratorNext,
    /// `Iterator.enumerate`, for `for i, el in xs`
    IteratorEnumerate,
    /// `get(value, field)`, the field that reflection gives, where nothing else is called `get`
    Get,
    /// `Copy.copy`, for `x.copy`
    CopyCopy,
    /// the range types, for `a..b` when typeck wants the struct
    Range,
    RangeInclusive,
    /// `Try.branch` and `Try.fromResidual` with the two variants of the `ControlFlow` enum it returns, for `?`
    TryBranch,
    TryFromResidual,
    ControlFlowContinue,
    ControlFlowBreak,
    /// `old(x)` in an `ensures` condition: the value of `x` when the function was entered
    ContractOld,
    /// the functions of `std.fmt` that an f-string is built with
    FormatStart,
    FormatText,
    FormatDisplay,
    FormatDebug,
    FormatDone,
    FormatDisplaySpec,
    FormatDebugSpec,
    /// a hole with a format spec that is not built: no function, typeck says so
    FormatSpec,
}

/// A path as written, with what resolve could decide. `resolution` is the longest prefix that names a definition,
/// local or primitive; `tail` is the rest, which depends on a type (trait-impl methods, `T.make()`,
/// unattached methods, inferred receivers) and which typeck resolves. A path that is fully resolved has an
/// empty tail.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub resolution: Resolution,
    pub generics: Arr<Type>,
    pub tail: Arr<TailSegment>,
    pub span: Span,
}

/// One segment of the type-relative part of a path, with its own generic arguments (`T.make<int>`).
#[derive(Debug, Clone, PartialEq)]
pub struct TailSegment {
    pub name: Ident,
    pub generics: Arr<Type>,
}

impl Path {
    pub fn new(resolution: Resolution, span: Span) -> Self {
        Self {
            resolution,
            generics: Arr::new(),
            tail: Arr::new(),
            span,
        }
    }

    pub fn error(span: Span) -> Self {
        Self::new(Resolution::Error, span)
    }

    /// `true` for a path that names a local or a capture: the expression reads a variable.
    pub fn is_variable(&self) -> bool {
        matches!(
            self.resolution,
            Resolution::Local(_) | Resolution::Capture(_)
        )
    }

    pub fn is_resolved(&self) -> bool {
        self.tail.is_empty() && self.resolution != Resolution::Error
    }
}

/// Where a node came from. Source nodes carry no tag; a node that lowering made up says which sugar it
/// belongs to and which source span that sugar was written at, so typeck can word its fault from the tag
/// ("a `for` loop needs an iterator").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Source,
    Desugar { kind: DesugarKind, source: Span },
}

impl Origin {
    pub fn desugar(kind: DesugarKind, source: Span) -> Self {
        Self::Desugar { kind, source }
    }

    pub fn is_source(&self) -> bool {
        matches!(self, Origin::Source)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesugarKind {
    /// `for el in xs { .. }`
    ForLoop,
    /// `for cond { .. }`
    WhileLoop,
    /// `for .. limit n { } else { }`
    LimitedLoop,
    /// `value?`
    Try,
    /// `x.copy`
    Copy,
    /// `[for ..]` and `T.[for ..]`
    Generator,
    /// a `'label: { .. }` block
    LabeledBlock,
    /// the `Some`/`None` of an optional value written `?T`
    Optional,
    /// a closure parameter that is a pattern: `Fn{(a, b) => ..}`
    ClosureParameter,
    /// the call a variant block of one function stands for
    Shorthand,
    /// `f"..{value}.."`
    Format,
}

impl DesugarKind {
    /// What the printer says in the comment of a desugared line.
    pub fn description(self) -> &'static str {
        match self {
            Self::ForLoop => "for loop",
            Self::WhileLoop => "while loop",
            Self::LimitedLoop => "limited loop",
            Self::Try => "`?`",
            Self::Copy => "`.copy`",
            Self::Generator => "generator",
            Self::LabeledBlock => "labelled block",
            Self::Optional => "optional value",
            Self::ClosureParameter => "closure parameter pattern",
            Self::Shorthand => "function shorthand",
            Self::Format => "f-string",
        }
    }
}
