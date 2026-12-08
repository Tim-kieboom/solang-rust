use tokenizer::token::{Ident, Literal};
use utils::{collections::array::Arr, define_str_enum, impl_sol_ids, span::Span};

use crate::{Spanned, StatementId};

impl_sol_ids!(ExpressionId, BodyId);

pub type Expression = Spanned<ExpressionKind>;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ExpressionKind {
    Literal(Literal),
    Binding(DeclarePattern),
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
        args: Arr<ExpressionId>,
        callee: Option<ExpressionId>,
    },
    If(If),
    For(For),
    Break,
    Continue,
    Return(Option<ExpressionId>),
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
pub struct For {}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Body {
    pub id: BodyId,
    pub span: Span,
    pub statements: Arr<StatementId>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum DeclarePattern {
    Variable(Ident),
    // todo tuple de/contructor `(a, b)` or `(a, ...)`
    // todo typed de/contructor `Foo{a, b}` or `Foo{a, b, ...}` or `Some(a)`
    // todo array de/contructor `[a, b]` or `[a, ...]` or `List.[a, ...]`
}

pub type UnaryOperator = Spanned<UnaryOperatorKind>;
define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum UnaryOperatorKind {
        Negative => "-",    10,
        Not => "!",         10,
    }
}

pub type BinaryOperator = Spanned<BinaryOperatorKind>;
define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum BinaryOperatorKind {
        Add => "+",         8,
        Sub => "-",         8,
        Mul => "*",         9,
        Div => "/",         9,
        Rem => "%",         9,

        And => "&",         6,
        Or => "|",          4,
        Xor => "^",         5,
        ShiftLeft => "<<",  7,
        ShiftRight => ">>", 7,

        Eq => "==",         2,
        NotEq => "!=",      2,
        Lesser => "<",      3,
        Greater => ">",     3,
        LesserEQ => "<=",   3,
        GreaterEq => ">=",  3,

        LogicalOr => "||",  0,
        LogicalAnd => "&&", 1,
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

impl BinaryOperatorKind {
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
