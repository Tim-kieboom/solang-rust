use std::sync::Arc;

use tokenizer::token::{Ident, symbol::Symbol};
use utils::{
    bitflags, collections::array::Arr, define_str_enum, define_symbols, impl_sol_ids, span::Span,
};

use crate::{
    Attribute, BinaryOperatorKind, BodyId, EnumDeclaration, ExpressionId, ImplDeclaration,
    Lifetime, LifetimeParameter, Mutable, Spanned, StructDeclaration, TraitDeclaration,
    TypeAliasDeclaration, TypeModifier, TypeNode, UnionDeclaration,
};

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
    /// `left = right`, or a compound assignment `left += right` (`op` says which)
    Assign {
        left: ExpressionId,
        operator: AssignOperator,
        right: ExpressionId,
    },
    Return {
        value: Option<ExpressionId>,
    },
    Struct(StructDeclaration),
    Union(UnionDeclaration),
    Enum(EnumDeclaration),
    Trait(TraitDeclaration),
    TypeAlias(TypeAliasDeclaration),
    Impl(ImplDeclaration),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Declare {
    pub attributes: Arr<Attribute>,
    pub is_public: bool,
    pub right: ExpressionId,
    pub pattern: DeclarePattern,
    pub visibility: Visibility,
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
    pub attributes: Arr<Attribute>,
    pub name: Ident,
    pub kind: FunctionKind,
    pub modifier: TypeModifier,
    /// `async name(..)` (GRAMMAR 5.22)
    pub is_async: bool,
    /// `<'a, 'b: 'a, T>`: the lifetimes come first
    pub lifetimes: Arr<LifetimeParameter>,
    pub generics: Arr<Generic>,
    pub parameters: Arr<Parameter>,
    pub return_type: TypeNode,
    /// `requires` / `ensures` clauses in front of the body (GRAMMAR 10.2, a proposal)
    pub contracts: Arr<Contract>,
    pub visibility: Visibility,
}

/// `requires cond`, `requires.debug cond`, `ensures cond` (GRAMMAR 10.2).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Contract {
    pub kind: ContractKind,
    pub condition: ExpressionId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ContractKind {
    Requires,
    /// `requires.debug`: off in release builds
    RequiresDebug,
    Ensures,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum Generic {
    /// `<T>` or `<T: Trait + 'a>`.
    Type(GenericType),
    /// `<'a>`.
    Lifetime(Lifetime),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GenericType {
    pub name: Ident,
    /// `<T: A + B>` and `where T: A + B` both end up here.
    pub bounds: Arr<TypeNode>,
    /// `T: 'a`: every reference inside `T` outlives `'a`
    pub lifetime_bounds: Arr<Lifetime>,
    /// `<R = This>`: the type used when none is given (GRAMMAR 3.1)
    pub default: Option<TypeNode>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum FunctionKind {
    Normal,
    Method {
        ty: TypeNode,
        this: ParameterThis,
    },
    /// `Type::This.(name str) body`: converts a value into `ty`. The signature has zero parameters (the
    /// default value) or one (the value to convert); the return type is `ty`.
    Cast {
        ty: TypeNode,
    },
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DeclarePattern {
    pub kind: DeclareKind,
    pub ty: Option<TypeNode>,
    pub modifier: TypeModifier,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Visibility {
    #[default]
    Private,
    Pub,
    PubThis,
    PubCrate,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum DeclareKind {
    Discard,
    Variable(Ident),
    /// `(a, mut b)`
    Tuple(Arr<DeclarePattern>),
    /// `Run(result:, faults: found, ..)`, `Wrapper<int>(inner:)`, `Pair(left, right)`, `Triple(first, ..)`: a struct,
    /// variant or constant name (it starts uppercase) with its fields. A field is named (`name:`,
    /// `name: pattern`) or positional; whether the name takes which is for the checker (GRAMMAR 5.6).
    Constructor {
        name: Ident,
        generics: Arr<TypeNode>,
        fields: Arr<FieldPattern>,
        /// a trailing `..`
        rest: bool,
    },
    /// `(id:, name: n, ..)`: every field is named
    NamedTuple {
        fields: Arr<FieldPattern>,
        rest: bool,
    },
    // todo array de/contructor `[a, b]` or `[a, ...]` or `List.[a, ...]`
}

/// One field of a constructor or named tuple pattern: `pattern` (positional, no name), `name:` (binds a
/// variable called `name`) or `name: pattern`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FieldPattern {
    pub name: Option<Ident>,
    pub pattern: Option<DeclarePattern>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ParameterThis {
    pub ty: ThisType,
    pub lifetime: Option<Lifetime>,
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
    pub fn to_parameter_this(self, lifetime: Option<Lifetime>) -> ParameterThis {
        ParameterThis { ty: self, lifetime }
    }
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
    pub attributes: Arr<Attribute>,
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
        ShiftLeftAssign => "<<=", Symbol::ShiftLeftAssign,
        ShiftRightAssign => ">>=", Symbol::ShiftRightAssign,
    }
);

define_symbols! {
    /// `=` and the compound assignments. The parser keeps the operator instead of desugaring `a += b`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum AssignOperator {
        Assign => "=", Symbol::Assign,
        Add => "+=", Symbol::AddAssign,
        Sub => "-=", Symbol::SubAssign,
        Mul => "*=", Symbol::MulAssign,
        Div => "/=", Symbol::DivAssign,
        Rem => "%=", Symbol::RemAssign,
        And => "&=", Symbol::AndAssign,
        Or => "|=", Symbol::OrAssign,
        Xor => "^=", Symbol::XorAssign,
        ShiftLeft => "<<=", Symbol::ShiftLeftAssign,
        ShiftRight => ">>=", Symbol::ShiftRightAssign,
        AddWrap => "+%=", Symbol::AddWrapAssign,
        SubWrap => "-%=", Symbol::SubWrapAssign,
        MulWrap => "*%=", Symbol::MulWrapAssign,
        AddSat => "+|=", Symbol::AddSatAssign,
        SubSat => "-|=", Symbol::SubSatAssign,
        MulSat => "*|=", Symbol::MulSatAssign,
    }
}

impl AssignOperator {
    /// The binary operator a compound assignment applies, `None` for `=`.
    pub fn binary_operator(self) -> Option<BinaryOperatorKind> {
        match self {
            Self::Assign => None,
            Self::Add => Some(BinaryOperatorKind::Add),
            Self::Sub => Some(BinaryOperatorKind::Sub),
            Self::Mul => Some(BinaryOperatorKind::Mul),
            Self::Div => Some(BinaryOperatorKind::Div),
            Self::Rem => Some(BinaryOperatorKind::Rem),
            Self::And => Some(BinaryOperatorKind::And),
            Self::Or => Some(BinaryOperatorKind::Or),
            Self::Xor => Some(BinaryOperatorKind::Xor),
            Self::ShiftLeft => Some(BinaryOperatorKind::ShiftLeft),
            Self::ShiftRight => Some(BinaryOperatorKind::ShiftRight),
            Self::AddWrap => Some(BinaryOperatorKind::AddWrap),
            Self::SubWrap => Some(BinaryOperatorKind::SubWrap),
            Self::MulWrap => Some(BinaryOperatorKind::MulWrap),
            Self::AddSat => Some(BinaryOperatorKind::AddSat),
            Self::SubSat => Some(BinaryOperatorKind::SubSat),
            Self::MulSat => Some(BinaryOperatorKind::MulSat),
        }
    }
}

impl Function {
    pub fn new(signature: InnerFunctionSignature, body: BodyId) -> Self {
        Self {
            signature: FunctionSignature::from(signature),
            body,
        }
    }
}

impl Declare {
    pub fn new(kind: DeclareKind, right: ExpressionId) -> Self {
        Self {
            attributes: Arr::new(),
            is_public: false,
            right,
            pattern: DeclarePattern {
                kind,
                ty: None,
                modifier: TypeModifier::Immut,
            },
            visibility: Visibility::Private,
        }
    }

    pub fn apply_visibility(mut self, visibility: Visibility) -> Self {
        self.visibility = visibility;
        self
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

define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum StatementTag {
        Import => "Import",
        Declare => "Variable Declaration",
        Function => "Function",
        Assign => "Assignment",
        Return => "Return",
        Expression => "Expression",
        Struct => "Struct",
        Union => "Union",
        Enum => "Enum",
        Trait => "Trait",
        TypeAlias => "Type alias",
        Impl => "Impl",
    }
}

impl StatementKind {
    pub fn to_tag(&self) -> StatementTag {
        match self {
            StatementKind::Import => StatementTag::Import,
            StatementKind::Declare(_) => StatementTag::Declare,
            StatementKind::Function(_) => StatementTag::Function,
            StatementKind::Assign { .. } => StatementTag::Assign,
            StatementKind::Return { .. } => StatementTag::Return,
            StatementKind::Expression { .. } => StatementTag::Expression,
            StatementKind::Struct(_) => StatementTag::Struct,
            StatementKind::Union(_) => StatementTag::Union,
            StatementKind::Enum(_) => StatementTag::Enum,
            StatementKind::Trait(_) => StatementTag::Trait,
            StatementKind::TypeAlias(_) => StatementTag::TypeAlias,
            StatementKind::Impl(_) => StatementTag::Impl,
        }
    }
}
