//! Items: the signatures of definitions. A signature never holds a body, only the [`BodyId`] of it, so
//! `typeOf(def)` never forces a body (pipeline plan). Members (methods, trait methods, impl members) are
//! definitions of their own, and their owner lists their `DefId`s.

use ast::{
    AliasKind, Asyncness, Attribute, Constness, ContractKind, InvariantKind, Lifetime,
    LifetimeParameter, Mutable, ParameterThis, Safety, Semantics, ViewKind, Visibility,
};
use collect::DefId;
use utils::{collections::array::Arr, span::Span};
use vocab::Ident;

use crate::{BodyId, Type};

#[derive(Debug, Clone)]
pub struct Item {
    pub def: DefId,
    pub span: Span,
    pub attributes: Arr<Attribute>,
    pub visibility: Visibility,
    pub kind: ItemKind,
}

impl Item {
    /// Whether a `#[real(..)]` of the item names the capability `kind` (GRAMMAR 11.5).
    pub fn asks_for_real(&self, kind: &str) -> bool {
        self.attributes
            .iter()
            .filter(|attribute| &*attribute.name == "real")
            .flat_map(|attribute| attribute.arguments.iter().flatten())
            .any(|word| &*word.text == kind)
    }
}

#[derive(Debug, Clone)]
pub enum ItemKind {
    Function(Box<Function>),
    Struct(Struct),
    Enum(Enum),
    Trait(Trait),
    Alias(Alias),
    Implementation(Implementation),
    /// a package-level constant or global (`MAX := 10`)
    Global(Global),
    /// the item did not lower; its fault is already reported
    Error,
}

#[derive(Debug, Clone)]
pub struct Generics {
    pub lifetimes: Arr<LifetimeParameter>,
    pub parameters: Arr<GenericParameter>,
    /// how many of the leading `parameters` are declared by the type head (`Wrapper<T>::`), not after the
    /// name of the item
    pub from_head: usize,
}

#[derive(Debug, Clone)]
pub struct GenericParameter {
    pub name: Ident,
    /// `const N uint`: the type of the value the parameter stands for
    pub constant: Option<Type>,
    /// `<T: A + B>` and `where T: A + B`
    pub bounds: Arr<Type>,
    /// `T: 'a`
    pub lifetime_bounds: Arr<Lifetime>,
    /// `<R = This>`
    pub default: Option<Type>,
}

impl Generics {
    pub fn none() -> Self {
        Self {
            lifetimes: Arr::new(),
            parameters: Arr::new(),
            from_head: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Function {
    pub name: Ident,
    pub kind: FunctionKind,
    pub asyncness: Asyncness,
    pub safety: Safety,
    /// `mut` as a modifier of the whole function was removed (O118); this is the `const`-ness of a `const`
    /// function (slice 4)
    pub constness: Constness,
    pub generics: Generics,
    pub parameters: Arr<Parameter>,
    pub return_type: Type,
    /// `where This: Sized`: the bounds a method puts on the type it is of
    pub this_bounds: Arr<Type>,
    pub contracts: Arr<Contract>,
    /// `None` for a trait method without a default and for a foreign function
    pub body: Option<BodyId>,
    /// set for a function of an `extern` block
    pub foreign: Option<ast::Foreign>,
    /// a constant of a method block, which is a `Method` without `this`
    pub constant: bool,
}

#[derive(Debug, Clone)]
pub enum FunctionKind {
    Normal,
    Method {
        r#type: Type,
        this: ParameterThis,
    },
    /// `Type::This.(name str) body`
    Cast {
        r#type: Type,
    },
    /// an associated constant of a trait or an impl, a function without parameters that gives its value
    Constant,
}

#[derive(Debug, Clone)]
pub struct Parameter {
    pub attributes: Arr<Attribute>,
    pub name: Ident,
    pub mutable: Mutable,
    pub r#type: Type,
    /// the default argument is a body of its own
    pub default: Option<BodyId>,
}

#[derive(Debug, Clone)]
pub struct Contract {
    pub kind: ContractKind,
    pub condition: BodyId,
}

#[derive(Debug, Clone)]
pub struct Struct {
    pub semantics: Semantics,
    pub view: ViewKind,
    pub generics: Generics,
    pub fields: Arr<Field>,
    pub holds: Arr<Ident>,
    pub invariants: Arr<Invariant>,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub attributes: Arr<Attribute>,
    pub visibility: Visibility,
    pub write_visibility: Visibility,
    pub name: Ident,
    pub r#type: Type,
    pub default: Option<BodyId>,
}

#[derive(Debug, Clone)]
pub struct Invariant {
    pub kind: InvariantKind,
    pub condition: BodyId,
}

#[derive(Debug, Clone)]
pub struct Enum {
    pub semantics: Semantics,
    pub view: ViewKind,
    pub generics: Generics,
    /// `enum Color as u8`
    pub representation: Option<Type>,
    pub variants: Arr<Variant>,
    pub holds: Arr<Ident>,
    pub invariants: Arr<Invariant>,
}

#[derive(Debug, Clone)]
pub struct Variant {
    pub attributes: Arr<Attribute>,
    pub name: Ident,
    pub shape: VariantShape,
    /// `Red = 1`
    pub discriminant: Option<BodyId>,
}

#[derive(Debug, Clone)]
pub enum VariantShape {
    Unit,
    /// `Circle(int)`, `Lex(#[from] LexFault)`
    Tuple(Arr<PayloadItem>),
    /// `Rect(w int, h int)`
    Named(Arr<NamedField>),
}

#[derive(Debug, Clone)]
pub struct PayloadItem {
    pub attributes: Arr<Attribute>,
    pub r#type: Type,
}

#[derive(Debug, Clone)]
pub struct NamedField {
    pub name: Ident,
    pub r#type: Type,
}

#[derive(Debug, Clone)]
pub struct Trait {
    pub generics: Generics,
    pub supertraits: Arr<Type>,
    pub associated_types: Arr<TraitAssociatedType>,
    /// the methods, each a definition of its own
    pub methods: Arr<DefId>,
    pub laws: Arr<Law>,
}

#[derive(Debug, Clone)]
pub struct TraitAssociatedType {
    /// its definition, a member of the trait
    pub def: DefId,
    pub name: Ident,
    pub bounds: Arr<Type>,
    pub default: Option<Type>,
}

#[derive(Debug, Clone)]
pub struct Law {
    pub name: Ident,
    pub parameters: Arr<Parameter>,
    pub body: BodyId,
}

#[derive(Debug, Clone)]
pub struct Alias {
    pub generics: Generics,
    pub view: ViewKind,
    pub alias: AliasKind,
    /// who may cast a value of the base into a `distinct` type
    pub base_visibility: Visibility,
    pub r#type: Type,
    /// `limit 0..=100`
    pub limit: Option<BodyId>,
}

#[derive(Debug, Clone)]
pub struct Implementation {
    pub generics: Generics,
    pub receiver: Type,
    pub constness: Constness,
    /// several for the stacked `impl(A, B) {}`
    pub traits: Arr<Type>,
    pub associated_types: Arr<AssociatedType>,
    pub members: Arr<DefId>,
}

#[derive(Debug, Clone)]
pub struct AssociatedType {
    pub name: Ident,
    pub r#type: Type,
}

#[derive(Debug, Clone)]
pub struct Global {
    pub r#type: Option<Type>,
    pub mutable: Mutable,
    /// the initializer, a body of its own
    pub value: BodyId,
}
