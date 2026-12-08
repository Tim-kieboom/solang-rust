use tokenizer::token::{Ident, symbol::Symbol};
use utils::{bitflags, collections::array::Arr, define_symbols, impl_sol_ids, span::Span};

use crate::{BodyId, DeclarePattern, ExpressionId, Spanned, TypeModifier, TypeNodeId};

impl_sol_ids!(StatementId, FunctionId);

pub type Statement = Spanned<StatementKind>;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum StatementKind {
    //import data is in File
    Import,
    Expression {
        value: ExpressionId,
        ends_semicolon: bool,
    },
    Function(FunctionId),
    Declare(Declare),
    Assign {
        left: ExpressionId,
        right: ExpressionId,
    },
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Declare {
    pub is_public: bool,
    pub right: ExpressionId,
    pub modifier: TypeModifier,
    pub pattern: DeclarePattern,
    pub ty: Option<TypeNodeId>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Function {
    pub signature: FunctionSignature,
    pub body: BodyId,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FunctionSignature {
    pub span: Span,
    pub name: Ident,
    pub kind: FunctionKind,
    pub parameter: Arr<Parameter>,
    pub return_type: Option<TypeNodeId>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum FunctionKind {
    Normal,
    Method { ty: TypeNodeId, this: ThisType },
}

bitflags! {
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    pub struct ThisType: u8 {
        /// example if equals `int.func()`
        NONE = 0,
        /// example if contains `int.func(this)`
        HAS_THIS = 1 << 0,
        /// example if contains `int.func(mut this)`
        HAS_MUT = 1 << 1,
        /// example if contains `int.func(&this)`
        HAS_REF = 1 << 2,
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Parameter {
    pub is_mut: bool,
    pub name: Ident,
    pub ty: TypeNodeId,
}

define_symbols!(

    /// Assignment operators for variable assignment and modification.
    ///
    /// These operators are used to assign values to variables, with various
    /// compound assignment forms.
    #[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
    pub enum AssignType {
        /// Declaration assignment (`:=`).
        Declaration => ":=", Symbol::Declare,

        /// Simple assignment (`=`).
        Assign => "=", Symbol::Assign,
        AddAssign => "+=", Symbol::AddAssign,
        SubAssign => "-=", Symbol::SubAssign,
        MulAssign => "*=", Symbol::MulAssign,
        DivAssign => "/=", Symbol::DivAssign,
        ModAssign => "%=", Symbol::RemAssign,
        BitAndAssign => "&=", Symbol::AndAssign,
        BitOrAssign => "|=", Symbol::OrAssign,
        BitXorAssign => "^=", Symbol::XorAssign,
    }
);

impl Declare {
    pub const fn new(pattern: DeclarePattern, right: ExpressionId) -> Self {
        Self {
            ty: None,
            right,
            pattern,
            modifier: TypeModifier::Immut,
            is_public: false,
        }
    }

    pub fn apply_type(mut self, value: Option<TypeNodeId>) -> Self {
        self.ty = value;
        self
    }

    pub fn apply_modifier(mut self, value: TypeModifier) -> Self {
        self.modifier = value;
        self
    }

    pub fn apply_ispublic(mut self, value: bool) -> Self {
        self.is_public = value;
        self
    }
}
