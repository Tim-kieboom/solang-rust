use tokenizer::token::{Ident, Literal};
use utils::{Precedence, collections::array::Arr, define_str_enum, impl_sol_ids, span::Span};

use crate::{DeclarePattern, Lifetime, Spanned, StatementId, TypeNode};

impl_sol_ids!(ExpressionId, BodyId);

pub type Expression = Spanned<ExpressionKind>;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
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
        mutable: bool,
    },
    Deref(ExpressionId),
    /// `a..b`, `a..`, `..b`, `a..=b`, `..`
    Range {
        start: Option<ExpressionId>,
        end: Option<ExpressionId>,
        inclusive: bool,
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
    /// `value.copy`
    Copy(ExpressionId),
    /// `int.('a')` converts, `int.()` is the default value of the type.
    Cast {
        ty: TypeNode,
        value: Option<ExpressionId>,
    },
    /// `[1, 2, 3]`
    Array(Arr<ExpressionId>),
    /// `.(1, "a")`
    Tuple(Arr<ExpressionId>),
    /// `.{id: 1, name: "a"}`
    NamedTuple(Arr<FieldValue>),
    /// `Data{text, value: 2, ..}`
    Struct(StructLiteral),
}

/// One `name: value` entry of a struct or named tuple literal. `value` is `None` for the shorthand `name`,
/// which takes the value of the variable with that name.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FieldValue {
    pub name: Ident,
    pub value: Option<ExpressionId>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StructLiteral {
    pub name: Ident,
    /// `Point<int>{..}`: the type arguments, empty when none are written
    pub generics: Arr<TypeNode>,
    pub fields: Arr<FieldValue>,
    /// the trailing `..`: the fields not listed take their default value
    pub rest: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct If {
    pub condition: ExpressionId,
    pub then: BodyId,
    pub branch: Option<IfBranch>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum IfBranch {
    If(Box<If>),
    Else(BodyId),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct For {
    /// `'outer: for ..`
    pub label: Option<Lifetime>,
    pub kind: ForKind,
    pub body: BodyId,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Match {
    pub subject: ExpressionId,
    pub arms: Arr<MatchArm>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MatchArm {
    pub pattern: MatchPattern,
    pub guard: Option<ExpressionId>,
    pub body: ExpressionId,
    pub span: Span,
}

pub type MatchPattern = Spanned<MatchPatternKind>;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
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
        inclusive: bool,
    },
    /// `(a, 1)`, `()`
    Tuple(Arr<MatchPattern>),
    /// `a | b | c`
    Or(Arr<MatchPattern>),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Body {
    pub id: BodyId,
    pub span: Span,
    pub statements: Arr<StatementId>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum VariablePattern {
    Discard,
    Variable(Ident),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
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
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum UnaryOperatorKind {
        Negative => "-",            Precedence::new(10),
        Not => "!",                 Precedence::new(10),
    }
}

pub type BinaryOperator = Spanned<BinaryOperatorKind>;
define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum BinaryOperatorKind {
        Add => "+",                 Precedence::new(8),
        Sub => "-",                 Precedence::new(8),
        Mul => "*",                 Precedence::new(9),
        Pow => "**",                Precedence::new(10),
        Div => "/",                 Precedence::new(9),
        Rem => "%",                 Precedence::new(9),
        Root => "</",               Precedence::new(11),

        And => "&",                 Precedence::new(6),
        Or => "|",                  Precedence::new(4),
        Xor => "^",                 Precedence::new(5),
        ShiftLeft => "<<",          Precedence::new(7),
        ShiftRight => ">>",         Precedence::new(7),

        Eq => "==",                 Precedence::new(3),
        NotEq => "!=",              Precedence::new(3),
        Lesser => "<",              Precedence::new(3),
        Greater => ">",             Precedence::new(3),
        LesserEQ => "<=",           Precedence::new(3),
        GreaterEq => ">=",          Precedence::new(3),

        LogicalAnd => "&&",         Precedence::new(2),
        LogicalOr => "||",          Precedence::new(1),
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
            Self::Pow => Assoc::Right,
            Self::Range | Self::RangeInclusive => Assoc::None,
            _ if self.is_relational() => Assoc::None,
            _ => Assoc::Left,
        }
    }

    pub fn is_range(self) -> bool {
        matches!(self, Self::Range | Self::RangeInclusive)
    }

    /// The operator spelled by `symbol`, if it is one (the single token -> operator table).
    pub fn from_symbol(symbol: tokenizer::token::symbol::Symbol) -> Option<Self> {
        symbol.as_str().parse().ok()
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
        match self {
            BinaryOperatorKind::Add
            | BinaryOperatorKind::Sub
            | BinaryOperatorKind::Mul
            | BinaryOperatorKind::Div
            | BinaryOperatorKind::Rem => true,
            _ => false,
        }
    }

    pub fn is_bitwise(self) -> bool {
        match self {
            BinaryOperatorKind::Or
            | BinaryOperatorKind::And
            | BinaryOperatorKind::Xor
            | BinaryOperatorKind::ShiftLeft
            | BinaryOperatorKind::ShiftRight => true,
            _ => false,
        }
    }

    pub fn is_relational(self) -> bool {
        match self {
            BinaryOperatorKind::Eq
            | BinaryOperatorKind::NotEq
            | BinaryOperatorKind::Lesser
            | BinaryOperatorKind::Greater
            | BinaryOperatorKind::LesserEQ
            | BinaryOperatorKind::GreaterEq => true,
            _ => false,
        }
    }

    pub fn is_logical(&self) -> bool {
        match self {
            BinaryOperatorKind::LogicalAnd | BinaryOperatorKind::LogicalOr => true,
            _ => false,
        }
    }
}
