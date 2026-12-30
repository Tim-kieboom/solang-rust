use std::sync::Arc;

use utils::{
    bitflags, collections::array::Arr, collections::shared_str::SharedStr, define_str_enum,
    impl_sol_ids, span::Span,
};
use vocab::Ident;

use crate::{
    Attribute, BinaryOperatorKind, BodyId, EnumDeclaration, ExpressionId, ImplDeclaration,
    Lifetime, LifetimeParameter, Mutable, Spanned, StructDeclaration, TraitDeclaration,
    TypeAliasDeclaration, TypeModifier, TypeNode,
};

impl_sol_ids!(StatementId, FunctionId);

pub type Statement = Spanned<StatementKind>;

#[derive(Debug, Clone)]
pub enum StatementKind {
    /// a `struct`, `enum` or `type` in the block of its owner (GRAMMAR 2.11)
    MemberType {
        owner: crate::TypeNode,
        /// the type parameters of the owner, which are the member's too and are not written there
        generics: Arr<crate::GenericType>,
        item: StatementId,
    },
    //import data is in File
    Import,
    /// an `import` in a body, which holds its own data
    BodyImport(Arr<crate::Import>),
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
    Enum(EnumDeclaration),
    Trait(TraitDeclaration),
    TypeAlias(TypeAliasDeclaration),
    Impl(ImplDeclaration),
    ExternBlock(ExternBlock),
}

#[derive(Debug, Clone)]
pub struct Declare {
    pub attributes: Arr<Attribute>,
    pub right: ExpressionId,
    pub pattern: DeclarePattern,
    pub visibility: Visibility,
}

#[derive(Debug, Clone)]
pub struct Function {
    pub signature: FunctionSignature,
    pub body: BodyId,
}

pub type FunctionSignature = Arc<InnerFunctionSignature>;

/// `extern "C" ( .. )` (GRAMMAR 5.21): functions that are not written in sol. `"C"` is the only ABI there is.
#[derive(Debug, Clone)]
pub struct ExternBlock {
    pub attributes: Arr<Attribute>,
    pub functions: Arr<ExternFunction>,
}

/// A signature in an `extern` block.
#[derive(Debug, Clone)]
pub struct ExternFunction {
    pub foreign: Foreign,
    pub signature: FunctionSignature,
}

/// What makes a function foreign.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foreign {
    /// the name the linker knows it by: that of `#[extern(name(".."))]`, or its own
    pub symbol: SharedStr,
    pub safety: Safety,
}

/// Whether a call needs an `unsafe` block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Safety {
    Safe,
    Unsafe,
}
#[derive(Debug, Clone)]
pub struct InnerFunctionSignature {
    pub span: Span,
    /// `span` without the body: what a fault about the whole function is shown at.
    pub head: Span,
    pub attributes: Arr<Attribute>,
    pub name: Ident,
    pub kind: FunctionKind,
    pub modifier: TypeModifier,
    /// `unsafe name(..)` (GRAMMAR 2.2)
    pub safety: Safety,
    /// `async name(..)` (GRAMMAR 5.22)
    pub asyncness: crate::Asyncness,
    /// `<'a, 'b: 'a, T>`: the lifetimes come first
    pub lifetimes: Arr<LifetimeParameter>,
    pub generics: Arr<GenericType>,
    pub parameters: Arr<Parameter>,
    pub return_type: TypeNode,
    /// `where This: Sized`: the bounds a method puts on the type it is of
    pub this_bounds: Arr<TypeNode>,
    /// `Map<K, V>::where K: PartialEq {`: the bounds of the block on what its head declares
    pub head_bounds: Arr<GenericType>,
    /// `<T> [..]T::{`: the names declared in front of the head of the block, which are among `generics` too
    pub block_generics: Arr<Ident>,
    /// `S::{ const NAME Type => value }`: a constant of the type, which is a `Method` without `this`
    pub constant: bool,
    /// `requires` / `ensures` clauses in front of the body (GRAMMAR 10.2, a proposal)
    pub contracts: Arr<Contract>,
    pub visibility: Visibility,
}

/// `requires cond`, `requires.debug cond`, `ensures cond` (GRAMMAR 10.2).
#[derive(Debug, Clone)]
pub struct Contract {
    pub kind: ContractKind,
    pub condition: ExpressionId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractKind {
    Requires,
    /// `requires.debug`: off in release builds
    RequiresDebug,
    Ensures,
}

/// `<T>` or `<T: Trait + 'a>`.
#[derive(Debug, Clone)]
pub struct GenericType {
    pub name: Ident,
    /// `const N uint`: a value that the instance is made for, of this type
    pub constant: Option<TypeNode>,
    /// `<T: A + B>` and `where T: A + B` both end up here.
    pub bounds: Arr<TypeNode>,
    /// `T: 'a`: every reference inside `T` outlives `'a`
    pub lifetime_bounds: Arr<Lifetime>,
    /// `<R = This>`: the type used when none is given (GRAMMAR 3.1)
    pub default: Option<TypeNode>,
}

#[derive(Debug, Clone)]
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
    /// `const NAME Type [=> value]` in a trait or an impl, an associated constant (GRAMMAR 2.3). The signature
    /// has no parameters; its return type is the type of the constant.
    Constant,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeclarePattern {
    pub kind: DeclareKind,
    pub ty: Option<TypeNode>,
    pub modifier: TypeModifier,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Visibility {
    #[default]
    Private,
    Pub,
    PubThis,
    PubCrate,
}

#[derive(Debug, Clone, PartialEq)]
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
        rest: crate::RestMarker,
    },
    /// `(id:, name: n, ..)`: every field is named
    NamedTuple {
        fields: Arr<FieldPattern>,
        rest: crate::RestMarker,
    },
    // todo array de/contructor `[a, b]` or `[a, ...]` or `List.[a, ...]`
}

/// One field of a constructor or named tuple pattern: `pattern` (positional, no name), `name:` (binds a
/// variable called `name`) or `name: pattern`.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldPattern {
    pub name: Option<Ident>,
    pub pattern: Option<DeclarePattern>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParameterThis {
    pub ty: ThisType,
    pub lifetime: Option<Lifetime>,
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone)]
pub struct Parameter {
    pub attributes: Arr<Attribute>,
    pub mutable: Mutable,
    pub name: Ident,
    pub ty: TypeNode,
    pub default: Option<ExpressionId>,
}

define_str_enum! {
    /// `=` and the compound assignments. The parser keeps the operator instead of desugaring `a += b`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum AssignOperator {
        Assign => "=",
        Add => "+=",
        Sub => "-=",
        Mul => "*=",
        Div => "/=",
        Rem => "%=",
        And => "&=",
        Or => "|=",
        Xor => "^=",
        ShiftLeft => "<<=",
        ShiftRight => ">>=",
        AddWrap => "+%=",
        SubWrap => "-%=",
        MulWrap => "*%=",
        AddSat => "+|=",
        SubSat => "-|=",
        MulSat => "*|=",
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
}

define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum StatementTag {
        Import => "Import",
        MemberType => "Member Type",
        Declare => "Variable Declaration",
        Function => "Function",
        Assign => "Assignment",
        Return => "Return",
        Expression => "Expression",
        Struct => "Struct",
        Enum => "Enum",
        Trait => "Trait",
        TypeAlias => "Type alias",
        Impl => "Impl",
        ExternBlock => "Extern block",
    }
}

impl StatementKind {
    pub fn to_tag(&self) -> StatementTag {
        match self {
            StatementKind::Import | StatementKind::BodyImport(_) => StatementTag::Import,
            StatementKind::MemberType { .. } => StatementTag::MemberType,
            StatementKind::Declare(_) => StatementTag::Declare,
            StatementKind::Function(_) => StatementTag::Function,
            StatementKind::Assign { .. } => StatementTag::Assign,
            StatementKind::Return { .. } => StatementTag::Return,
            StatementKind::Expression { .. } => StatementTag::Expression,
            StatementKind::Struct(_) => StatementTag::Struct,
            StatementKind::Enum(_) => StatementTag::Enum,
            StatementKind::Trait(_) => StatementTag::Trait,
            StatementKind::TypeAlias(_) => StatementTag::TypeAlias,
            StatementKind::Impl(_) => StatementTag::Impl,
            StatementKind::ExternBlock(_) => StatementTag::ExternBlock,
        }
    }
}
