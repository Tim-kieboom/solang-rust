use utils::collections::shared_str::SharedStr;
use utils::{Precedence, collections::array::Arr, define_str_enum, impl_sol_ids, span::Span};
use vocab::{Ident, Literal};

use crate::{
    Asyncness, Capture, DeclarePattern, IsKind, Lifetime, Mutable, RangeKind, RestMarker, Spanned,
    SpawnKind, StatementId, TaskKind, TypeNode, VariantMode,
};

impl_sol_ids!(ExpressionId, BodyId);

pub type Expression = Spanned<ExpressionKind>;

#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    /// none literal `()`
    None,
    Literal(Literal),
    Binding(VariablePattern),
    Body(BodyId),
    Unary {
        left: ExpressionId,
        operator: UnaryOperator,
    },
    Binary {
        left: ExpressionId,
        operator: BinaryOperator,
        right: ExpressionId,
    },
    Call {
        name: Ident,
        args: Arr<Argument>,
        /// `f<int>(x)`: the type arguments, empty when none are written
        generics: Arr<TypeNode>,
        callee: Option<ExpressionId>,
    },
    /// `(a.run)(x)`, `g(1)(2)`: a call of what an expression gives, which has no name
    CallValue {
        callee: ExpressionId,
        args: Arr<Argument>,
    },
    If(If),
    For(For),
    Match(Match),
    /// `break`, `break 'outer`, `break value`, `break 'outer value`
    Break {
        label: Option<Lifetime>,
        value: Option<ExpressionId>,
    },
    /// `continue`, `continue 'outer`
    Continue {
        label: Option<Lifetime>,
    },
    /// `'name: { .. }`: a block that `break 'name value` leaves early (5.37)
    Labeled {
        label: Lifetime,
        body: BodyId,
    },
    /// `return [value]` as the whole body of a match arm. Anywhere else `return` is a statement
    /// (`StatementKind::Return`), so a pass that looks for returns must handle both.
    Return(Option<ExpressionId>),
    Ref {
        left: ExpressionId,
        mutable: Mutable,
    },
    Deref(ExpressionId),
    /// `a..b`, `a..`, `..b`, `a..=b`, `..`
    Range {
        start: Option<ExpressionId>,
        end: Option<ExpressionId>,
        kind: RangeKind,
    },
    /// `target[index]`; the index may be a `Range`
    Index {
        target: ExpressionId,
        index: ExpressionId,
    },
    /// `target.name` (a call is `Call` with a callee)
    Field {
        target: ExpressionId,
        name: Ident,
    },
    /// `value?`
    Try(ExpressionId),
    /// `.Circle(3)`, `.Empty`, `.Rect(w: 1, h: 2)`: a variant whose enum is inferred (GRAMMAR 5.8)
    Variant {
        name: Ident,
        /// `None` without parentheses
        args: Option<Arr<Argument>>,
    },
    /// `f"text {value}"`: an owned `str` built of its pieces
    Format(Arr<FormatPiece>),
    /// `value.Variant{..}` and `value->Variant{..}`: one block of a variant chain (GRAMMAR 5.8). A chain
    /// is nested left to right, `v.Ok{it}.Err{0}` is an `Err` access on an `Ok` access.
    VariantAccess {
        value: ExpressionId,
        name: Ident,
        /// `value.Variant{x => expr}`: the explicit name of the payload
        binding: Option<Ident>,
        body: BodyId,
        /// `->`: maps the payload instead of matching
        mode: VariantMode,
        /// whether `value` is the block before it in the chain: parentheses end one
        continues: bool,
    },
    /// `value.else{..}`: the end of a variant chain
    VariantElse {
        value: ExpressionId,
        body: BodyId,
        continues: bool,
    },
    /// `value is pattern`, `value is not pattern` (GRAMMAR 5.6): a boolean
    Is {
        value: ExpressionId,
        pattern: MatchPattern,
        kind: IsKind,
    },
    /// `value.copy`
    Copy(ExpressionId),
    /// `int.('a')` converts, `int.()` is the default value of the type.
    Cast {
        ty: TypeNode,
        value: Option<ExpressionId>,
    },
    /// `int.` with nothing after the dot: the cast of the type as a function value
    CastFunction(TypeNode),
    /// `[1, 2, 3]`
    Array(Arr<ExpressionId>),
    /// `[dyn]f64.[1.0, 2.0]`, `List<int>.[1, 2]`: an array cast (GRAMMAR 2.4)
    ArrayCast {
        ty: TypeNode,
        items: Arr<ExpressionId>,
    },
    /// `[for i, el in xs => f(el)]`, `[for xs]` (GRAMMAR 5.7): an array built from an iteration.
    Generator(Generator),
    /// `List.[for el in xs => f(el)]`: the generator goes to the array cast of the type.
    GeneratorCast {
        ty: TypeNode,
        generator: Generator,
    },
    /// `Fn{it + 1}`, `Fn{a, b => a + b}`, `Fn{=> 1}` (GRAMMAR 5.10). `params` is `None` for the implicit
    /// `it` (no `=>`), and empty for `Fn{=> ..}`.
    Closure {
        /// `Fn{weak w, x => ..}`: the weak captures, before the parameters (GOL.md 4), gol only
        weak: Arr<Ident>,
        params: Option<Arr<crate::DeclarePattern>>,
        body: BodyId,
        /// `async Fn{..}` (GRAMMAR 5.22)
        asyncness: Asyncness,
        /// `move Fn{..}` (GRAMMAR 5.25)
        capture: Capture,
    },
    /// `sol { .. }`: sol code inside a gol function (GOL.md 6), gol only
    SolBlock(BodyId),
    /// `unsafe { .. }` (GRAMMAR 5.12)
    Unsafe(BodyId),
    /// `const if`, `const for`, `const match` or `const { .. }` (GRAMMAR 5.13), of what stands after the
    /// `const`
    Const(ExpressionId),
    /// `X.type`, on the path `X`
    TypeInfo(ExpressionId),
    /// `value.await` (GRAMMAR 5.22)
    Await(ExpressionId),
    /// `task { .. }` and `task.blocking { .. }`: a structured scope (GRAMMAR 5.22)
    Task {
        kind: TaskKind,
        body: BodyId,
    },
    /// `spawn { .. }` and `spawn.parallel { .. }`: concurrent work, the value is a `Task<T>` (GRAMMAR 5.22)
    Spawn {
        kind: SpawnKind,
        body: BodyId,
    },
    /// `(1, "a")`, or `(1,)`
    Tuple(Arr<ExpressionId>),
    /// `(id: 1, name: "a")`, or `(id:, name:)`
    NamedTuple(Arr<FieldValue>),
}

/// The `for` of a generator, without its brackets. The shorthand `for xs` has no `element` and no `body`.
#[derive(Debug, Clone, PartialEq)]
pub struct Generator {
    pub index: Option<DeclarePattern>,
    pub element: Option<DeclarePattern>,
    pub source: ExpressionId,
    pub body: Option<ExpressionId>,
}

/// One `name: value` entry of a named tuple literal. `value` is `None` for the shorthand `name`,
/// which takes the value of the variable with that name.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldValue {
    pub name: Ident,
    pub value: Option<ExpressionId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct If {
    pub condition: ExpressionId,
    pub then: BodyId,
    pub branch: Option<IfBranch>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IfBranch {
    If(Box<If>),
    Else(BodyId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct For {
    /// `'outer: for ..`
    pub label: Option<Lifetime>,
    pub kind: ForKind,
    pub body: BodyId,
    pub limit: Option<Limit>,
}

/// `limit rounds .. else { otherwise }`
#[derive(Debug, Clone, PartialEq)]
pub struct Limit {
    pub rounds: ExpressionId,
    pub otherwise: BodyId,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)] // `Foreach` is rare and boxing its patterns would touch every consumer
pub enum ForKind {
    Loop,
    While(ExpressionId),
    Foreach {
        index: Option<DeclarePattern>,
        element: DeclarePattern,
        collection: ExpressionId,
    },
}

/// `match subject { pattern [if guard] => body, ... }`
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub subject: ExpressionId,
    pub arms: Arr<MatchArm>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub pattern: MatchPattern,
    pub guard: Option<ExpressionId>,
    pub body: ExpressionId,
    pub span: Span,
}

pub type MatchPattern = Spanned<MatchPatternKind>;

#[derive(Debug, Clone, PartialEq)]
pub enum MatchPatternKind {
    /// `_`
    Wildcard,
    /// `name`: matches anything and binds it
    Binding(Ident),
    /// `1`, `-1`, `'a'`, `"text"`, `true`
    Literal(Literal),
    /// `1..5`, `1..=5`, `..5`, `5..`
    Range {
        start: Option<Literal>,
        end: Option<Literal>,
        kind: RangeKind,
    },
    /// `(a, 1)`, `()`
    Tuple(Arr<MatchPattern>),
    /// `(id:, name: n, ..)`: a named tuple, every field named
    NamedTuple(PatternFields),
    /// `[]`, `[a, b]`, `[first, ..rest]`, `[.., last]` (GRAMMAR 5.6)
    Slice(Arr<SlicePattern>),
    /// `a | b | c`
    Or(Arr<MatchPattern>),
    /// `mut name`
    MutBinding(Ident),
    /// `n @ 1..=9`: binds `n` and tests the pattern
    At {
        name: Ident,
        pattern: Box<MatchPattern>,
    },
    /// `&pat`, `&mut pat`
    Ref {
        mutable: Mutable,
        pattern: Box<MatchPattern>,
    },
    /// A variant, struct or constant: `None`, `.Some(x)`, `Shape.Rect(w:, h: 0)`, `Run(result:, ..)`, `.Field(..)`.
    /// The path is the written names (`Shape.Rect` is two segments); `leading_dot` is a variant of the
    /// expected type (`.Some`).
    Path {
        leading_dot: bool,
        segments: Arr<Ident>,
        fields: Option<PatternFields>,
    },
}

/// One slot of a slice pattern.
#[derive(Debug, Clone, PartialEq)]
pub enum SlicePattern {
    Item(MatchPattern),
    /// `..` or `..rest`
    Rest(Option<Ident>),
}

/// `(x, y: 0, ..)`: the parenthesised part of a variant or struct pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternFields {
    pub fields: Arr<PatternField>,
    /// the trailing `..`
    pub rest: RestMarker,
}

/// `pattern` (positional), `name:` (binds `name`) or `name: pattern`.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternField {
    pub name: Option<Ident>,
    pub pattern: Option<MatchPattern>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub id: BodyId,
    pub span: Span,
    pub statements: Arr<StatementId>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VariablePattern {
    Discard,
    Variable(Ident),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Argument {
    pub name: Option<Ident>,
    pub value: ExpressionId,
}

impl Argument {
    pub fn new(value: ExpressionId) -> Self {
        Self { name: None, value }
    }
}

pub type UnaryOperator = Spanned<UnaryOperatorKind>;
define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum UnaryOperatorKind {
        Negative => "-",            Precedence::new(11),
        Not => "!",                 Precedence::new(11),
    }
}

pub type BinaryOperator = Spanned<BinaryOperatorKind>;
define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum BinaryOperatorKind {
        Add => "+",                 Precedence::new(9),
        Sub => "-",                 Precedence::new(9),
        Mul => "*",                 Precedence::new(10),
        Pow => "**",                Precedence::new(11),
        Div => "/",                 Precedence::new(10),
        Rem => "%",                 Precedence::new(10),
        Root => "</",               Precedence::new(12),

        // overflow operators (GRAMMAR 12.4): the precedence of the base operator
        AddWrap => "+%",            Precedence::new(9),
        SubWrap => "-%",            Precedence::new(9),
        MulWrap => "*%",            Precedence::new(10),
        AddSat => "+|",             Precedence::new(9),
        SubSat => "-|",             Precedence::new(9),
        MulSat => "*|",             Precedence::new(10),
        AddChecked => "+?",         Precedence::new(9),
        SubChecked => "-?",         Precedence::new(9),
        MulChecked => "*?",         Precedence::new(10),
        DivChecked => "/?",         Precedence::new(10),
        RemChecked => "%?",         Precedence::new(10),

        And => "&",                 Precedence::new(7),
        Or => "|",                  Precedence::new(5),
        Xor => "^",                 Precedence::new(6),
        ShiftLeft => "<<",          Precedence::new(8),
        ShiftRight => ">>",         Precedence::new(8),

        Eq => "==",                 Precedence::new(4),
        NotEq => "!=",              Precedence::new(4),
        Lesser => "<",              Precedence::new(4),
        Greater => ">",             Precedence::new(4),
        LesserEQ => "<=",           Precedence::new(4),
        GreaterEq => ">=",          Precedence::new(4),

        LogicalAnd => "&&",         Precedence::new(3),
        LogicalOr => "||",          Precedence::new(2),
        // `a implies b` (GRAMMAR 10.2): between `||` and ranges, right-associative
        Implies => "implies",       Precedence::new(1),
        Range => "..",              Precedence::new(0),
        RangeInclusive => "..=",    Precedence::new(0),
    }
}
impl UnaryOperatorKind {
    /// keeps its numaric type so `-u8 -> u8`
    pub fn is_numaric(self) -> bool {
        self == Self::Negative
    }

    /// always returns bool type so `!bool -> bool`
    pub fn is_boolean(self) -> bool {
        self == Self::Not
    }
}

/// How operators of the same precedence group (GRAMMAR 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assoc {
    Left,
    Right,
    /// Not chainable: `a < b < c` and `a..b..c` are errors.
    None,
}

impl BinaryOperatorKind {
    pub fn assoc(self) -> Assoc {
        match self {
            Self::Pow | Self::Implies => Assoc::Right,
            Self::Range | Self::RangeInclusive => Assoc::None,
            _ if self.is_relational() => Assoc::None,
            _ => Assoc::Left,
        }
    }

    pub fn is_range(self) -> bool {
        matches!(self, Self::Range | Self::RangeInclusive)
    }

    /// keeps its numaric type so `u8 + u8 -> u8`
    pub fn is_numaric(self) -> bool {
        self.is_arithmetic() || self.is_bitwise()
    }

    /// always returns bool type so `u8 == u8 -> bool`
    pub fn is_boolean(self) -> bool {
        self.is_relational() || self.is_logical()
    }

    pub fn is_arithmetic(self) -> bool {
        matches!(
            self,
            BinaryOperatorKind::Add
                | BinaryOperatorKind::Sub
                | BinaryOperatorKind::Mul
                | BinaryOperatorKind::Div
                | BinaryOperatorKind::Rem
                | BinaryOperatorKind::AddWrap
                | BinaryOperatorKind::SubWrap
                | BinaryOperatorKind::MulWrap
                | BinaryOperatorKind::AddSat
                | BinaryOperatorKind::SubSat
                | BinaryOperatorKind::MulSat
        )
    }

    pub fn is_bitwise(self) -> bool {
        matches!(
            self,
            BinaryOperatorKind::Or
                | BinaryOperatorKind::And
                | BinaryOperatorKind::Xor
                | BinaryOperatorKind::ShiftLeft
                | BinaryOperatorKind::ShiftRight
        )
    }

    pub fn is_relational(self) -> bool {
        matches!(
            self,
            BinaryOperatorKind::Eq
                | BinaryOperatorKind::NotEq
                | BinaryOperatorKind::Lesser
                | BinaryOperatorKind::Greater
                | BinaryOperatorKind::LesserEQ
                | BinaryOperatorKind::GreaterEq
        )
    }

    pub fn is_logical(&self) -> bool {
        matches!(
            self,
            BinaryOperatorKind::LogicalAnd
                | BinaryOperatorKind::LogicalOr
                | BinaryOperatorKind::Implies
        )
    }
}

/// A part of an f-string.
#[derive(Debug, Clone, PartialEq)]
pub enum FormatPiece {
    /// written as it is
    Text(SharedStr),
    /// `{value}`, or `{value:spec}`
    Value {
        value: ExpressionId,
        spec: Option<Box<FormatSpec>>,
    },
}

/// `[[fill]align][sign]['#']['0'][width]['.' precision][type]` (GRAMMAR 5.1).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormatSpec {
    pub fill: Option<char>,
    pub align: Option<FormatAlign>,
    pub sign: Sign,
    pub form: Form,
    pub zeros: Zeros,
    pub width: Option<FormatCount>,
    pub precision: Option<FormatCount>,
    pub trait_of: FormatTrait,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatAlign {
    Left,
    Center,
    Right,
}

/// Whether `+` asks for the sign of a number that is not negative.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sign {
    #[default]
    Negative,
    Always,
}

/// `#`: the alternate form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Form {
    #[default]
    Usual,
    Alternate,
}

/// `0`: a number is filled up with zeros after its sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Zeros {
    #[default]
    None,
    Pad,
}

/// A width or a precision.
#[derive(Debug, Clone, PartialEq)]
pub enum FormatCount {
    Number(u32),
    /// `{expression}`
    Value(ExpressionId),
}

/// The trait a hole writes its value with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormatTrait {
    #[default]
    Display,
    Debug,
    LowerHex,
    UpperHex,
    Octal,
    Binary,
    LowerExp,
    UpperExp,
}
