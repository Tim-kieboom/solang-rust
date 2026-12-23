//! Type declarations: `struct`, `union` and `enum` (GRAMMAR 2.6 - 2.8). Their methods (`)::{ ... }`) are
//! ordinary method functions that follow the declaration in the item list.

use tokenizer::token::Ident;
use utils::collections::array::Arr;

use crate::{
    AliasKind, Attribute, BodyId, Constness, ExpressionId, FunctionSignature, Generic,
    InvariantKind, LifetimeParameter, TupleField, TypeNode, ViewKind, Visibility,
};

/// `struct Data<T>(text str, mut(crate) value int = 1)`
/// Whether a declared type is a plain value or a reference type (GOL.md 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Semantics {
    /// `struct`, `enum`: copied where sol would move
    #[default]
    Value,
    /// `shared struct`, `shared enum`: every value is a handle to one object
    Shared,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StructDeclaration {
    pub attributes: Arr<Attribute>,
    pub visibility: Visibility,
    /// `struct` is a value, `shared struct` a reference type (GOL.md 3, gol only)
    pub semantics: Semantics,
    pub name: Ident,
    /// `struct Pair&['a, 'b](..)`: the named lifetimes of a view type.
    pub lifetimes: Arr<LifetimeParameter>,
    pub generics: Arr<Generic>,
    /// `struct Lexer&(..)`: a view type, with one hidden lifetime unless `lifetimes` names them.
    pub view: ViewKind,
    pub fields: Arr<StructField>,
    /// `holds fs, clock` (GRAMMAR 11.2, a proposal)
    pub holds: Arr<Ident>,
    /// `invariant expr` clauses (GRAMMAR 10.4, a proposal)
    pub invariants: Arr<Invariant>,
}

/// `invariant cond`, or `invariant.test cond` (checked only under `sol test`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Invariant {
    pub kind: InvariantKind,
    pub condition: ExpressionId,
}

/// `law name(params) { .. }` in a trait (GRAMMAR 10.5, a proposal).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Law {
    pub name: Ident,
    pub parameters: Arr<crate::Parameter>,
    pub body: BodyId,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StructField {
    pub attributes: Arr<Attribute>,
    /// Who can read the field (`pub`, `pub(crate)`, ...).
    pub visibility: Visibility,
    /// Who can write the field: `mut(crate)` is `PubCrate`, `mut(this)` is `PubThis`; `Private` without `mut`.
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

/// One unnamed item of a tuple-like payload, with the attributes in front of it (`#[from] LexFault`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PayloadItem {
    pub attributes: Arr<Attribute>,
    pub ty: TypeNode,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum VariantKind {
    /// `Empty`
    Unit,
    /// `Circle(int)`, `Lex(#[from] LexFault)`
    Tuple(Arr<PayloadItem>),
    /// `Rect{w int, h int}` in a union, `Rect(w int, h int)` in an enum
    Named(Arr<TupleField>),
}

/// `enum Color as u8 (Red = 1, Green)`
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnumDeclaration {
    pub attributes: Arr<Attribute>,
    pub visibility: Visibility,
    /// `enum` is a value, `shared enum` a reference type (GOL.md 3, gol only)
    pub semantics: Semantics,
    pub name: Ident,
    pub lifetimes: Arr<LifetimeParameter>,
    pub generics: Arr<Generic>,
    /// `enum Token&(..)`: a view type.
    pub view: ViewKind,
    /// The type of the values (`as u8`).
    pub representation: Option<TypeNode>,
    pub variants: Arr<EnumVariant>,
    /// `holds fs` (GRAMMAR 11.2, a proposal)
    pub holds: Arr<Ident>,
    pub invariants: Arr<Invariant>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnumVariant {
    pub attributes: Arr<Attribute>,
    pub name: Ident,
    /// `Circle(int)` or `Rect(w int, h int)`: the payload, written in `( )`.
    pub kind: VariantKind,
    pub value: Option<ExpressionId>,
}

/// `trait Name { method signatures, with or without a default body }`
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TraitDeclaration {
    pub attributes: Arr<Attribute>,
    pub visibility: Visibility,
    pub name: Ident,
    pub generics: Arr<Generic>,
    /// `trait Combine: Clone + Eq`
    pub supertraits: Arr<TypeNode>,
    pub methods: Arr<TraitMethod>,
    pub laws: Arr<Law>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TraitMethod {
    /// A method whose receiver type is the trait.
    pub signature: FunctionSignature,
    /// The default implementation, if there is one.
    pub body: Option<BodyId>,
}

/// `type Id := uint`, `type Meters := distinct f64`, `type Percent := u8 limit 0..=100` (GRAMMAR 2.10)
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TypeAliasDeclaration {
    pub attributes: Arr<Attribute>,
    pub visibility: Visibility,
    pub name: Ident,
    pub lifetimes: Arr<LifetimeParameter>,
    pub generics: Arr<Generic>,
    pub view: ViewKind,
    /// `distinct`: its own type, not an alias.
    pub alias: AliasKind,
    pub ty: TypeNode,
    /// `limit 0..=100`: a range expression with literal or constant bounds.
    pub limit: Option<ExpressionId>,
}

/// `impl Display { .. }`, `impl const Len len(&this) uint => ..`, `impl(Debug, Clone) {}` inside a method
/// block or after a declaration (GRAMMAR 2.3).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ImplDeclaration {
    pub attributes: Arr<Attribute>,
    /// The type the block belongs to.
    pub receiver: TypeNode,
    /// `impl<E> From<E>{..}`: generics of this one impl
    pub generics: Arr<Generic>,
    /// `impl const Len ..`: the `const` applies to the whole impl
    pub constness: Constness,
    /// The trait with its arguments; several for the stacked `impl(A, B) {}`.
    pub traits: Arr<TypeNode>,
    /// `type Output := int`
    pub associated_types: Arr<AssociatedTypeImpl>,
    /// The methods, as function statements.
    pub members: Arr<crate::StatementId>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AssociatedTypeImpl {
    pub name: Ident,
    pub ty: TypeNode,
}
