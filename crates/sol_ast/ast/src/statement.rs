use std::sync::Arc;

use tokenizer::token::{Ident, symbol::Symbol};
use utils::{bitflags, collections::array::Arr, define_symbols, impl_sol_ids, span::Span};

use crate::{BodyId, ExpressionId, Mutable, Spanned, TypeModifier, TypeNode};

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
    Return {
        value: Option<ExpressionId>,
    },
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Declare {
    pub is_public: bool,
    pub right: ExpressionId,
    pub pattern: DeclarePattern,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Function {
    pub signature: FunctionSignature,
    pub body: BodyId,
}

pub type FunctionSignature = Arc<InnerFunctionSignature>;
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct InnerFunctionSignature {
    pub span: Span,
    pub name: Ident,
    pub kind: FunctionKind,
    pub generics: Arr<Generic>,
    pub parameters: Arr<Parameter>,
    pub return_type: TypeNode,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Generic {
    pub name: Ident,
    pub bound: Option<TypeNode>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum FunctionKind {
    Normal,
    Method { ty: TypeNode, this: ThisType },
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DeclarePattern {
    pub kind: DeclareKind,
    pub ty: Option<TypeNode>,
    pub modifier: TypeModifier,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum DeclareKind {
    /// example `_ := 1`
    Discard,
    /// example `ident := 1`
    Variable(Ident),
    // todo tuple de/contructor `(a, b)` or `(a, ...)`
    // todo typed de/contructor `Foo{a, b}` or `Foo{a, b, ...}` or `Some(a)`
    // todo array de/contructor `[a, b]` or `[a, ...]` or `List.[a, ...]`
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

impl ThisType {
    pub fn as_mutable(&self) -> Mutable {
        if self.contains(Self::HAS_MUT) {
            Mutable::Mut
        } else {
            Mutable::Immut
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Parameter {
    pub mutable: Mutable,
    pub name: Ident,
    pub ty: TypeNode,
    pub default: Option<ExpressionId>,
}

define_symbols!(

    /// Assignment operators for variable assignment and modification.
    ///
    /// These operators are used to assign values to variables, with various
    /// compound assignment forms.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

impl Function {
    pub fn new(signature: InnerFunctionSignature, body: BodyId) -> Self {
        Self {
            signature: FunctionSignature::from(signature),
            body,
        }
    }
}

impl Declare {
    pub const fn new(kind: DeclareKind, right: ExpressionId) -> Self {
        Self {
            is_public: false,
            right,
            pattern: DeclarePattern {
                kind,
                ty: None,
                modifier: TypeModifier::Immut,
            },
        }
    }

    pub fn apply_type(mut self, value: Option<TypeNode>) -> Self {
        self.pattern.ty = value;
        self
    }

    pub fn apply_modifier(mut self, value: TypeModifier) -> Self {
        self.pattern.modifier = value;
        self
    }

    pub fn apply_ispublic(mut self, value: bool) -> Self {
        self.is_public = value;
        self
    }
}
