//! Type declarations: `struct`, `union` and `enum` (GRAMMAR 2.6 - 2.8). Their methods (`)::{ ... }`) are
//! ordinary method functions that follow the declaration in the item list.

use tokenizer::token::Ident;
use utils::collections::array::Arr;

use crate::{
    Attribute, BodyId, ExpressionId, FunctionSignature, Generic, LifetimeParameter, TupleField,
    TypeNode, Visibility,
};

/// `struct Data<T>(text str, mut(crate) value int = 1)`
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StructDeclaration {
    pub attributes: Arr<Attribute>,
    pub visibility: Visibility,
    pub name: Ident,
    pub lifetimes: Arr<LifetimeParameter>,
    pub generics: Arr<Generic>,
    pub fields: Arr<StructField>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StructField {
    pub attributes: Arr<Attribute>,
    /// Who can read the field (`pub`, `pub(crate)`, ...).
    pub visibility: Visibility,
    /// Who can write the field: `mut(crate)` is `PubCrate`, `mut(super)` is `PubSuper`; `Private` without `mut`.
    pub write_visibility: Visibility,
    pub name: Ident,
    pub ty: TypeNode,
    pub default: Option<ExpressionId>,
}

/// `union Shape(Empty, Circle(int), Rect{w int, h int})`
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UnionDeclaration {
    pub attributes: Arr<Attribute>,
    pub visibility: Visibility,
    pub name: Ident,
    pub variants: Arr<UnionVariant>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UnionVariant {
    pub attributes: Arr<Attribute>,
    pub name: Ident,
    pub kind: VariantKind,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum VariantKind {
    /// `Empty`
    Unit,
    /// `Circle(int)`
    Tuple(Arr<TypeNode>),
    /// `Rect{w int, h int}`
    Named(Arr<TupleField>),
}

/// `enum Color as u8 (Red = 1, Green)`
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnumDeclaration {
    pub attributes: Arr<Attribute>,
    pub visibility: Visibility,
    pub name: Ident,
    /// The type of the values (`as u8`).
    pub representation: Option<TypeNode>,
    pub variants: Arr<EnumVariant>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnumVariant {
    pub attributes: Arr<Attribute>,
    pub name: Ident,
    pub value: Option<ExpressionId>,
}

/// `trait Name { method signatures, with or without a default body }`
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TraitDeclaration {
    pub attributes: Arr<Attribute>,
    pub visibility: Visibility,
    pub name: Ident,
    pub methods: Arr<TraitMethod>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TraitMethod {
    /// A method whose receiver type is the trait.
    pub signature: FunctionSignature,
    /// The default implementation, if there is one.
    pub body: Option<BodyId>,
}
