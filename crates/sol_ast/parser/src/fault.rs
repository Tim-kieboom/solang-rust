#[cfg(debug_assertions)]
use faults::Backtrace;
use faults::{Details, FaultMode, Faultable};
use thiserror::Error;
use tokenizer::error::TokenFault;
use utils::define_tagged_enum;
use utils::span::Span;

use ast::{StatementTag, TypeModifier};

#[derive(Debug, Clone)]
pub struct Fault {
    pub span: Span,
    pub kind: FaultKind,
    pub mode: FaultMode,
    pub details: Details,
    #[cfg(debug_assertions)]
    pub backtrace: faults::Backtrace,
}

define_tagged_enum! {
    #[derive(Debug, Clone, Error)]
    pub enum FaultKind => FaultTag {
        #[error("{0}")]
        Token(#[from] tokenizer::error::TokenFaultKind),

        #[error("`{0}` is no ABI an `extern` block can have: only `\"C\"` is")]
        UnknownAbi(Box<str>),

        #[error("a loop with `limit` needs an `else` that says what happens when it wanted more rounds")]
        LimitWithoutElse,

        #[error("`else` of a loop needs a `limit`: it is not the `for .. else` of Python")]
        ElseWithoutLimit,

        #[error("a function in an `extern` block has no body")]
        BodyInExternBlock,

        #[error("`#[extern(..)]` belongs to a function of an `extern` block")]
        MisplacedExternAttribute,

        #[error("expected ident got `{0}`")]
        ExpectedIdent(Box<str>),

        #[error("ident invalid here")]
        InvalidForIdent,

        #[error("expected: `{}` but found: `{}`", expected, found)]
        ExpectedExactToken { expected: Box<str>, found: Box<str> },

        #[error("expected one of: [`{expected}`] but found: `{found}`")]
        ExpectedOneOfTokens { expected: Box<str>, found: Box<str> },

        #[error("'{0}' should be an assign symbol")]
        ExpectedAssignSymbol(Box<str>),

        #[error("`{0}` invalid in import")]
        InvalidInImport(Box<str>),
        #[error("invalid import path")]
        InvalidImportPath,
        #[error("an import group cannot be empty")]
        EmptyImportGroup,

        #[error("'{0}' should be ':='")]
        InvalidAssignSymbol(Box<str>),

        #[error("`{0}` is not a valid operator")]
        InvalidOperator(Box<str>),

        #[error("`{0}` is not a valid unary operator")]
        InvalidUnaryOperator(Box<str>),

        #[error("`{0}` is invalid as start of expression")]
        InvalidExpressionStart(Box<str>),

        #[error("can not have `{0}` in expression")]
        KeywordNotAllowedInExpression(Box<str>),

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
        InvalidSymbolHere(Box<str>),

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

        #[error("a name has no `&`: only a type that is written has it")]
        ViewMarkerOnName,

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

        #[error(
            "lifetimes are not written in `<..>`: a type names them after `&` (`Pair&['a, 'b]`), a function declares none"
        )]
        LifetimeInGenerics,

        #[error("a label goes before a `for` loop or a block")]
        LabelInInvalidContext,

        #[error("an empty statement: `;` needs a statement in front of it")]
        EmptyStatement,

        #[error("this is only allowed at the top level of a file, or is not supported yet")]
        TopLevelKeywordInBody,

        #[error("{0}")]
        RustSpelling(Box<str>),

        #[error("methods and casts can only be declared at the top level of a file")]
        MethodNotAtTopLevel,

        #[error("expected an item (a function, method, global, ...) at the top level of a file")]
        ExpectedItem,

        #[error("a member type stands only in the block attached to its owner's declaration")]
        MisplacedMemberType,

        #[error("a member type has the type parameters of its owner and none of its own")]
        GenericMemberType,

        #[error("visibility is not allowed on {0}")]
        VisibilityNotAllowed(Box<str>),

        #[error("a global cannot be `mut`")]
        GlobalMutable,

        #[error("a global must be `const`")]
        GlobalNotConst,

        #[error("`continue` cannot carry a value")]
        ContinueWithValue,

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
        LiteralOutOfRange,

        #[error("`{spec}` is not a format spec: `[[fill]align][sign]['#']['0'][width]['.' precision][type]`")]
        UnsupportedFormat { spec: Box<str> },

        #[error("a positional argument cannot follow a named argument")]
        PositionalAfterNamed,

        #[error("expected `(crate)` or `(this)` after `mut` on a field")]
        ExpectedWriteVisibility,

        #[error("a cast takes one parameter, or none for the default value")]
        CastParameterCount,

        #[error("a cast takes one value, or none for the default value")]
        CastValueCount,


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

    }
}

impl From<TokenFault> for Fault {
    fn from(value: TokenFault) -> Self {
        let (span, mode, kind, details) = value.into_parts();
        Self {
            mode,
            span,
            kind: kind.into(),
            details,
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

    fn name(&self) -> &'static str {
        match &self.kind {
            FaultKind::Token(kind) => kind.name(),
            kind => kind.name(),
        }
    }

    fn details(&self) -> &Details {
        &self.details
    }

    fn details_mut(&mut self) -> &mut Details {
        &mut self.details
    }

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &faults::Backtrace {
        &self.backtrace
    }

    fn new_fault(kind: FaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            details: Details::default(),
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: faults::Backtrace::capture_or_empty(),
        }
    }
}
