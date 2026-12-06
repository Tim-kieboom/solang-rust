use tokenizer::token::Ident;
use utils::{bitflags, collections::array::Arr, impl_sol_ids, span::Span};

use crate::{Binding, BodyId, ExpressionId, Spanned, TypeNodeId};

impl_sol_ids!(StatementId, FunctionId);

pub type Statement = Spanned<StatementKind>;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum StatementKind {
    Expression(ExpressionId),
    Function(FunctionId),
    Declare {
        is_mut: bool,
        binding: Binding,
        ty: Option<TypeNodeId>,
        right: ExpressionId,
    },
    Assign {
        variable: Ident,
        right: ExpressionId,
    },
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
