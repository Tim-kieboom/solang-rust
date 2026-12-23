use std::{fmt::Display, path::PathBuf};

use thiserror::Error;
use tokenizer::{
    error::TokenFault,
    token::{TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::define_tagged_enum;
use utils::{
    collections::id_arena::{ArenaId, IdArenaError},
    fault::{Backtrace, FaultMode, Faultable},
    span::Span,
};

use crate::{StatementTag, TypeModifier};

pub enum TryError<E, N> {
    Error(E),
    NotValue(N),
}

pub type Result<T = ()> = std::result::Result<T, Fault>;
pub type TryResult<T = (), N = Fault, E = Fault> = std::result::Result<T, TryError<E, N>>;

#[allow(non_snake_case)]
pub const fn TryOk<T, N, E>(value: T) -> TryResult<T, N, E> {
    Ok(value)
}

#[allow(non_snake_case)]
pub const fn TryNotValue<T, N>(err: N) -> TryResult<T, N> {
    Err(TryError::NotValue(err))
}

#[allow(non_snake_case)]
pub const fn TryErr<T, E, N>(fault: E) -> TryResult<T, N, E> {
    Err(TryError::Error(fault))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Fault {
    pub span: Span,
    pub kind: FaultKind,
    pub mode: FaultMode,
    #[cfg(debug_assertions)]
    pub backtrace: utils::fault::Backtrace,
}

define_tagged_enum! {
    #[derive(Debug, Clone, Error, serde::Serialize, serde::Deserialize)]
    pub enum FaultKind => FaultTag {
        #[error("{0}")]
        Token(#[from] tokenizer::error::TokenFaultKind),

        #[error("expected ident got `{0}`")]
        ExpectedIdent(TokenKind),

        #[error("ident invalid here")]
        InvalidForIdent,

        #[error("expected: `{}` but found: `{}`", expected, found)]
        ExpectedExactToken { expected: Box<str>, found: Box<str> },

        #[error("expected on of: [`{expected}`] but found: `{found}`")]
        ExpectedOneOfTokens { expected: Box<str>, found: Box<str> },

        #[error("'{0}' should be a assign symbool")]
        ExpectedAssignSymbol(TokenKind),

        #[error("{0}")]
        IdArena(Box<str>),

        #[error("`{0}` invalid in import")]
        InvalidInImport(TokenKind),
        #[error("invalid import path")]
        InvalidImportPath,
        #[error("an import group cannot be empty")]
        EmptyImportGroup,

        #[error("'{0}' should be ':='")]
        InvalidAssignSymbol(TokenKind),

        #[error("`{0}` is not a valid operator")]
        InvalidOperator(Box<str>),

        #[error("`{0}` is not a valid unary operator")]
        InvalidUnaryOperator(Box<str>),

        #[error("`{0}` is invalid as start of expression")]
        InvalidExpressionStart(Box<str>),

        #[error("can not have `{0}` in expression")]
        KeywordNotAllowedInExpression(Keyword),

        #[error("unexpected end of file while parsing expression")]
        UnexpectedEndOfFileInExpression,

        #[error("can not have 'else or 'else if' after 'else'")]
        DuplicateElseBranch,

        #[error("can not have more then one 'this' in methode")]
        DuplicateThisParameter,

        #[error("can not have 'this' in function without method type")]
        ThisParameterWithoutMethod,

        #[error("'{modifier}' cannot be applied to `{tag}` statement")]
        ModifierInvalidInStatement {
            modifier: TypeModifier,
            tag: StatementTag,
        },

        #[error("'mut' cannot be applied to constructor patterns. use per-field 'mut' instead")]
        MutOnConstructorPattern,

        #[error("a function has no `mut` modifier: its modifiers are `const` and `unsafe`")]
        MutOnFunction,

        #[error("expected variable name, `_`, `(`, or `{{` but found `{0}`")]
        ExpectedPatternStart(Box<str>),

        #[error("`{0}` is invalid")]
        InvalidSymbolHere(Symbol),

        #[error("expected type")]
        ExpectedType,

        // parser faults
        #[error("nested too deeply")]
        NestedTooDeeply,

        #[error("{0} is not supported yet")]
        Unsupported(Box<str>),

        #[error("newline before `{0}` needs a trailing `,`")]
        NewlineBeforeCloser(Box<str>),

        #[error("expected a newline or `;` after the statement")]
        ExpectedStatementEnd,

        #[error(
            "a `;` is only allowed between two statements on one line, or after the last expression of a block"
        )]
        MisplacedSemicolon,

        #[error("`{0}` is gol syntax: use it in a `.gol` file")]
        GolOnly(Box<str>),

        #[error("`{0}` is a reserved word and cannot be used as a name")]
        ReservedKeyword(Box<str>),

        #[error("`{0}` is a primitive type and cannot be used as a name")]
        ReservedTypeName(Box<str>),

        #[error("a doc comment must be followed by an item, field, variant, method or parameter")]
        MisplacedDoc,

        #[error("an attribute is not allowed before an expression")]
        MisplacedAttribute,

        #[error("an inner attribute `#![..]` must come before everything else in the file")]
        MisplacedInnerAttribute,

        #[error("the lifetime `'{0}` is declared twice")]
        DuplicateLifetime(Box<str>),

        #[error("`'static` needs no declaration and cannot be declared")]
        StaticLifetimeDeclared,

        #[error("an impl of several traits needs at least one trait")]
        EmptyStackedImpl,

        #[error("a stacked `impl(A, B)` has an empty body: write one `impl` per trait to give methods")]
        StackedImplBody,

        #[error("a variant names all its payload fields or none")]
        MixedPayloadFields,

        #[error("expected a lifetime such as `'a`")]
        ExpectedLifetime,

        #[error("lifetime parameters go before type parameters")]
        LifetimeAfterTypeParameter,

        #[error("a label goes before a `for` loop or a block")]
        LabelInInvalidContext,

        #[error("an empty statement: `;` needs a statement in front of it")]
        EmptyStatement,

        #[error("this is only allowed at the top level of a file, or is not supported yet")]
        TopLevelKeywordInBody,

        #[error("methods and casts can only be declared at the top level of a file")]
        MethodNotAtTopLevel,

        #[error("expected an item (a function, method, global, ...) at the top level of a file")]
        ExpectedItem,

        #[error("visibility is not allowed on {0}")]
        VisibilityNotAllowed(Box<str>),

        #[error("a global cannot be `mut`")]
        GlobalMutable,

        #[error("a global must be `const`")]
        GlobalNotConst,

        #[error("`continue` cannot carry a value")]
        ConinueWithValue,

        #[error("the left side of `:=` must be a name or a tuple pattern")]
        DeclareTargetNotPattern,

        #[error("the left side of an assignment must be a variable, field, index or deref")]
        InvalidAssignTarget,

        #[error("a named payload field takes no attribute; attributes go on unnamed payload items")]
        NamedPayloadAttribute,

        #[error("a generator head needs a pattern: write `for _ in n =>`")]
        MissingForPattern,

        #[error("a slice pattern has at most one `..`")]
        TwoSliceRests,

        #[error("a closure parameter list does not end with a comma")]
        DanglingClosureComma,

        #[error("a closure needs a body: `Fn{{it}}`, `Fn{{x => x}}`, `Fn{{=> 1}}`")]
        EmptyClosure,

        #[error("a tuple pattern needs at least one element")]
        EmptyTuplePattern,

        #[error("a pattern after a name needs at least one field or `..`: `Name(a)`, `Name(..)`")]
        EmptyConstructorPattern,

        #[error("type arguments cannot be empty")]
        EmptyTypeArguments,

        #[error("`()` is not a type, use `none`")]
        UnitIsNotAType,

        #[error("a tuple type is either all named or none named")]
        MixedTupleTypeNames,

        #[error("expected an array length, `_`, `&`, `dyn` or `]`")]
        ExpectedArrayLength,

        #[error("`this` is only allowed as the first parameter of a method")]
        ThisNotFirstParameter,

        #[error("generic parameters cannot be empty")]
        EmptyGenericParameters,

        #[error("`{0}` is not a generic parameter")]
        UnknownGenericParameter(Box<str>),

        #[error("a required parameter cannot follow an optional one")]
        RequiredAfterOptionalParameter,

        #[error("expected a function body: `{{` or `=>`")]
        ExpectedFunctionBody,

        #[error("an inclusive range `..=` needs an end")]
        InclusiveRangeWithoutEnd,

        #[error("ranges cannot be chained")]
        ChainedRange,

        #[error("this operator cannot be chained")]
        ChainedOperator,

        #[error("expected a member name after `.`")]
        ExpectedMemberName,

        #[error("an index cannot be empty")]
        EmptyIndex,

        #[error("integer literal out of range")]
        IntegerOutOfRange,

        #[error("a positional argument cannot follow a named argument")]
        PositionalAfterNamed,

        #[error("expected `(crate)` or `(this)` after `mut` on a field")]
        ExpectedWriteVisibility,

        #[error("a cast takes one parameter, or none for the default value")]
        CastParameterCount,

        #[error("a cast takes one value, or none for the default value")]
        CastValueCount,

        #[error("a struct literal in the head of an `if`, `for` or `match` needs parentheses")]
        StructLiteralInHead,

        #[error("`..` must be the last entry of a struct literal")]
        RestNotLast,

        #[error("a struct update `..` or `..base` must be the last argument, and there is only one")]
        UpdateNotLast,

        #[error("`t.0.1` reads as a number: write `(t.0).1`")]
        ChainedTupleIndex,

        #[error("a named tuple field needs a value: `name: value`")]
        ExpectedFieldValue,

        #[error("expected `,` or a newline after a match arm")]
        ExpectedMatchArmEnd,

        #[error("a match arm cannot be empty")]
        EmptyMatchArm,

        #[error("internal error mutex failed: {0}")]
        Mutex(Box<str>),

        #[error("not yet implemented: {0}")]
        Todo(String),
    }
}

#[derive(Debug, Clone, Error, serde::Serialize, serde::Deserialize)]
pub struct PathError {
    pub path: PathBuf,
    pub io_error: Box<str>,
}

impl<T> From<std::sync::PoisonError<T>> for FaultKind {
    fn from(value: std::sync::PoisonError<T>) -> Self {
        Self::Mutex(value.to_string().into())
    }
}

impl<Id: ArenaId> From<IdArenaError<Id>> for FaultKind {
    fn from(value: IdArenaError<Id>) -> Self {
        Self::IdArena(value.to_string().into_boxed_str())
    }
}

impl From<TokenFault> for Fault {
    fn from(value: TokenFault) -> Self {
        Self {
            mode: value.mode,
            span: value.span,
            kind: value.kind.into(),
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}

impl Faultable<FaultKind> for Fault {
    fn kind(&self) -> &FaultKind {
        &self.kind
    }

    fn span(&self) -> &Span {
        &self.span
    }

    fn mode(&self) -> &FaultMode {
        &self.mode
    }

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &utils::fault::Backtrace {
        &self.backtrace
    }

    fn new_fault(kind: FaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: utils::fault::Backtrace::capture_or_empty(),
        }
    }
}

/// Utility trait for converting `TryResult` to `Result<Option>` where None if NotValue.
pub trait ResultTryOk<T, E> {
    /// Utility trait for converting `TryResult` to `Result<Option>` where None if NotValue.
    fn try_ok(self) -> std::result::Result<Option<T>, E>;
}

/// Utility trait for converting `Result` to `TryResult`.
pub trait ResultTryErr<T, E> {
    /// Utility trait for converting `Result` to `TryResult`.
    fn try_err(self) -> TryResult<T, E>;
}

/// Utility trait for converting `Result` to `TryResult`.
pub trait ResultTryErrWith<T, E1> {
    /// Utility trait for converting `Result` to `TryResult`.
    fn try_err_with(self, func: impl FnOnce(E1) -> Fault) -> TryResult<T>;
}

/// Utility trait for converting `Result` to `TryResult`.
pub trait ResultTryNotValue<T, N, E> {
    /// Utility trait for converting `Result` to `TryResult`.
    fn try_not_value(self) -> TryResult<T, N, E>;
}

/// Utility trait for converting `Result` to `TryResult`.
pub trait ResultTryNotValueWith<T, N, E> {
    /// Utility trait for converting `Result` to `TryResult`.
    fn try_not_value_with(self, func: impl FnOnce(E) -> N) -> TryResult<T, N, E>;
}

/// Utility trait for merging `TryResult` to `SolResult`.
pub trait ToResult<T, E> {
    /// Utility trait for merging `TryResult` to `SolResult`.
    fn merge_to_result(self) -> std::result::Result<T, E>;
}

pub trait ResultTryMapErr<T, N, E1, E2> {
    fn map_try_err(self, func: impl FnOnce(E1) -> E2) -> TryResult<T, N, E2>;
}

pub trait ResultTryMapNotValue<T, N1, N2, E> {
    fn map_try_not_value(self, func: impl FnOnce(N1) -> N2) -> TryResult<T, N2, E>;
}

impl<T, E1> ResultTryErrWith<T, E1> for std::result::Result<T, E1> {
    fn try_err_with(self, func: impl FnOnce(E1) -> Fault) -> TryResult<T> {
        match self {
            Ok(v) => TryOk(v),
            Err(err) => TryErr(func(err)),
        }
    }
}

impl<T, N, E1, E2> ResultTryMapErr<T, N, E1, E2> for TryResult<T, N, E1> {
    fn map_try_err(self, func: impl FnOnce(E1) -> E2) -> TryResult<T, N, E2> {
        match self {
            Ok(v) => Ok(v),
            Err(TryError::Error(err)) => Err(TryError::Error(func(err))),
            Err(TryError::NotValue(err)) => Err(TryError::NotValue(err)),
        }
    }
}

impl<T, N1, N2, E> ResultTryMapNotValue<T, N1, N2, E> for TryResult<T, N1, E> {
    fn map_try_not_value(self, func: impl FnOnce(N1) -> N2) -> TryResult<T, N2, E> {
        match self {
            Ok(v) => Ok(v),
            Err(TryError::Error(err)) => Err(TryError::Error(err)),
            Err(TryError::NotValue(err)) => Err(TryError::NotValue(func(err))),
        }
    }
}

impl<T, E1, E2> ToResult<T, E1> for TryResult<T, E1, E2>
where
    E1: From<E2>,
{
    fn merge_to_result(self) -> std::result::Result<T, E1> {
        match self {
            Ok(val) => Ok(val),
            Err(TryError::Error(err)) => Err(err.into()),
            Err(TryError::NotValue(err)) => Err(err),
        }
    }
}

impl<T, N, E> ResultTryNotValue<T, N, E> for std::result::Result<T, E>
where
    N: From<E>,
{
    fn try_not_value(self) -> TryResult<T, N, E> {
        match self {
            Ok(val) => TryOk(val),
            Err(err) => Err(TryError::NotValue(err.into())),
        }
    }
}

impl<T, N, E> ResultTryNotValueWith<T, N, E> for std::result::Result<T, E> {
    fn try_not_value_with(self, func: impl FnOnce(E) -> N) -> TryResult<T, N, E> {
        match self {
            Ok(val) => TryOk(val),
            Err(err) => Err(TryError::NotValue(func(err))),
        }
    }
}

impl<T, E, N> ResultTryOk<T, E> for TryResult<T, N, E> {
    fn try_ok(self) -> std::result::Result<Option<T>, E> {
        match self {
            Ok(ok) => Ok(Some(ok)),
            Err(TryError::Error(err)) => Err(err),
            Err(TryError::NotValue(_)) => Ok(None),
        }
    }
}

impl<T, E1, E2> ResultTryErr<T, E2> for std::result::Result<T, E1>
where
    Fault: From<E1>,
{
    fn try_err(self) -> TryResult<T, E2> {
        match self {
            Ok(val) => TryOk(val),
            Err(err) => TryErr(err.into()),
        }
    }
}

impl PathError {
    pub fn new(io: std::io::Error, path: impl Into<PathBuf>) -> Self {
        Self {
            io_error: io.to_string().into_boxed_str(),
            path: path.into(),
        }
    }
}

impl Display for PathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        format_args!("error: {} at path: {:?}", self.io_error, self.path).fmt(f)
    }
}
