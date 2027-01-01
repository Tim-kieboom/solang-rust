//! The type of each item, and the [`Thir`] of a crate.

use hir::{BodyId, ExpressionId};
use std::collections::{BTreeMap, BTreeSet};

use ast::{AliasKind, CrateId, Mutable, Safety};
use collect::DefId;
use utils::{collections::array::Arr, span::Span};
use vocab::{Ident, Literal};

use crate::{Body, Type, TypeId, TypeTable};

/// An expression whose value is asked for at compile time: an array length, or what a `const` statement
/// goes by.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConstKey {
    pub body: BodyId,
    pub expression: ExpressionId,
    /// the type arguments of the instance of a template that asks
    pub instance: Vec<TypeId>,
    /// the values of the `const for` variables around it, in the order they are declared
    pub substitutions: Vec<ConstValue>,
}

/// A value that was worked out at compile time.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConstValue {
    None,
    Bool(bool),
    Char(char),
    Int(i128),
    Uint(u128),
    /// the bits of an `f64`
    Float(u64),
    Str(Box<str>),
    Reflected(Reflected),
}

/// What reflection gives (GRAMMAR 5.13): it exists only when compiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reflected {
    /// the `TypeInfo` of a type
    Type(TypeId),
    /// the fields of a struct
    Fields(TypeId),
    /// the variants of an enum
    Variants(TypeId),
    /// the field at this position of a struct
    Field(TypeId, usize),
    /// the variant at this position of an enum
    Variant(TypeId, usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Function(Signature),
    Struct(Struct),
    Enum(Enum),
    Alias(Alias),
    /// a `const`, with its type
    Global(TypeId),
    /// `Fn{ .. }`: the function that its body is, which is also a type of its own
    Closure(Closure),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Closure {
    pub signature: Signature,
    /// what it captures, in the order of the captures: a reference to each, or the value itself where it is
    /// moved in
    pub structure: Struct,
    /// what the body asks of the closure to run
    pub kind: CallKind,
    /// for a function or a cast that is used as a value: the closure has no body but what this says
    pub forwards: Option<Forward>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Forward {
    /// calls `function` with its arguments
    Function {
        function: DefId,
        generics: Arr<TypeId>,
    },
    /// converts its argument into its result
    Cast,
}

/// How a closure is called, and how a bound asks to call one: what is `Fn` is also `FnMut` and `FnOnce`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CallKind {
    /// through a `&`
    #[default]
    Fn,
    /// through a `&mut`
    FnMut,
    /// by value, which uses the closure up
    FnOnce,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Signature {
    pub name: Ident,
    /// the names of the type parameters, those of the type head first; [`Type::Parameter`](crate::Type)
    /// counts into them
    pub generics: Arr<Ident>,
    /// what each of `generics` asks of the type that takes its place
    pub bounds: Arr<Bounds>,
    /// the type a method or associated function is written on (`Point::`)
    pub receiver: Option<TypeId>,
    /// the type of `this`, for a method that takes it: the receiver or a reference to it
    pub this: Option<This>,
    pub parameters: Arr<Parameter>,
    pub return_type: TypeId,
    /// whether a call needs `unsafe`, as `unsafe` on a function or on a foreign declaration says
    pub safety: Safety,
    /// set for a function that is not written in sol
    pub foreign: Option<ast::Foreign>,
    /// what a call borrows; `None` when the signature cannot say
    pub borrowing: Option<Borrowing>,
}

/// What can borrow from each argument of a call, `this` first.
#[derive(Debug, Clone, PartialEq)]
pub struct Borrowing {
    pub arguments: Arr<ArgumentBorrows>,
    /// for a result that is a `This` with several lifetimes: what gets into each of them, by argument. Empty
    /// for any other result.
    pub result_lifetimes: Arr<Arr<LifetimeSources>>,
}

/// Which borrows of an argument get into one lifetime of a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifetimeSources {
    /// that of the reference the argument is
    pub reference: bool,
    /// those of what it holds, or what it refers to holds
    pub inner: bool,
}

/// Where what an argument borrows can end up.
#[derive(Debug, Clone, PartialEq)]
pub struct ArgumentBorrows {
    /// of the reference that the argument is; `None` for a parameter that is not written as one
    pub reference: Option<Arr<Sink>>,
    /// of what the argument holds, or what it refers to holds
    pub inner: Arr<Sink>,
    /// for `this` of a type with several lifetimes: which of them reach the result. Empty otherwise.
    pub lifetimes: Arr<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sink {
    Result,
    /// behind the `&mut` that this argument is
    Argument(usize),
    /// it has to live for the whole program
    Static,
}

/// What a type parameter asks of its type argument.
#[derive(Debug, Clone, PartialEq)]
pub struct Bounds {
    /// the traits it has to implement
    pub traits: Arr<DefId>,
    /// the type arguments of those of `traits` that are generic
    pub arguments: Arr<(DefId, Arr<TypeId>)>,
    pub size: Size,
    /// `Fn(A) R`: what it can be called with
    pub callable: Option<Callable>,
    /// `<R = L>`: the type of a parameter that nothing else decides
    pub default: Option<TypeId>,
}

impl Bounds {
    /// The type arguments of `r#trait`; none when it is not generic.
    pub fn arguments_of(&self, r#trait: DefId) -> &[TypeId] {
        self.arguments
            .iter()
            .find(|(it, _)| *it == r#trait)
            .map_or(&[], |(_, arguments)| arguments)
    }
}

/// The `(A) R` of a `Fn(A) R`.
#[derive(Debug, Clone, PartialEq)]
pub struct Callable {
    pub kind: CallKind,
    pub parameters: Arr<TypeId>,
    pub result: TypeId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Sized,
    /// `?Sized`
    MaybeUnsized,
}

/// What a call of a trait's method needs to find the method of an impl that runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Implementation {
    /// the type the impl is for, over its type parameters
    pub receiver: TypeId,
    /// how many type parameters the impl has
    pub parameters: usize,
    /// each method of a trait that the impl writes, with the one it writes
    pub methods: Arr<(DefId, DefId)>,
    /// for each method of `methods` whose trait is generic, the trait arguments of the impl, over the type
    /// parameters
    pub trait_arguments: Arr<(DefId, Arr<TypeId>)>,
    /// each associated type of a trait that the impl gives, with the type, over the type parameters
    pub associated_types: Arr<(DefId, TypeId)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct This {
    /// `mut this`: the binding can be assigned
    pub mutable: Mutable,
    pub r#type: TypeId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: Ident,
    pub mutable: Mutable,
    pub r#type: TypeId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Struct {
    pub generics: Arr<Ident>,
    pub fields: Arr<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Enum {
    pub generics: Arr<Ident>,
    pub variants: Arr<Variant>,
    /// for an enum `as` text, `char` or `bool`
    pub values: Option<EnumValues>,
    /// the bytes of the tag that `#[repr(..)]` asks for (GRAMMAR 5.31); the compiler chooses without one
    pub tag: Option<u64>,
}

/// The table of constants next to an enum: the `as` type, and a value for each variant in order.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumValues {
    pub r#type: TypeId,
    pub literals: Arr<Literal>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub name: Ident,
    /// those of a tuple-like variant are called `0`, `1`, ..
    pub fields: Arr<Field>,
    pub exit: Exit,
}

/// What `?` does with a value of a variant (GRAMMAR 5.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// its payload is the value of the `?`
    Stays,
    /// `#[pass]`: the function returns
    Passes,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: Ident,
    pub r#type: TypeId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alias {
    pub alias: AliasKind,
    /// the names of the type parameters, which only a `distinct` type has
    pub generics: Arr<Ident>,
    pub r#type: TypeId,
}

/// A template with type arguments: what it takes and gives with them, and its body.
#[derive(Debug, Clone)]
pub struct Instance {
    pub def: DefId,
    pub arguments: Box<[TypeId]>,
    pub signature: Signature,
    pub body: Body,
}

/// The typed items of one crate, in definition order, and what the types of other crates it names hold.
#[derive(Debug, Clone)]
pub struct Thir {
    krate: CrateId,
    types: TypeTable,
    items: BTreeMap<DefId, Item>,
    /// what is needed of other crates and is no item of this one: the structs and `distinct` types that a type
    /// here names, for their layout, and the signatures of the functions called here
    foreign: BTreeMap<DefId, Item>,
    /// the typed body of a function or the initializer of a constant, by the item
    bodies: BTreeMap<DefId, Body>,
    /// the functions that are checked for each set of type arguments they are used with
    templates: BTreeSet<DefId>,
    /// the typed bodies of those, with the type arguments of each
    instances: Vec<Instance>,
    /// the typed expressions whose values are asked for at compile time and not known yet
    queries: Vec<(ConstKey, Body)>,
    /// the limits of loops that are constants, and where each is written
    limits: Vec<(DefId, Span)>,
    /// the typed default values, by the function or struct and the position of the parameter or field
    defaults: BTreeMap<(DefId, usize), Body>,
    implementations: Vec<Implementation>,
    main_error: Option<TypeId>,
    /// the type that each function with an `impl` result returns
    hidden: BTreeMap<DefId, TypeId>,
}

impl Thir {
    pub fn new(krate: CrateId) -> Self {
        Self {
            krate,
            types: TypeTable::new(),
            items: BTreeMap::new(),
            foreign: BTreeMap::new(),
            bodies: BTreeMap::new(),
            templates: BTreeSet::new(),
            instances: Vec::new(),
            queries: Vec::new(),
            limits: Vec::new(),
            defaults: BTreeMap::new(),
            implementations: Vec::new(),
            main_error: None,
            hidden: BTreeMap::new(),
        }
    }

    pub fn krate(&self) -> CrateId {
        self.krate
    }

    /// The types that the ids in the items stand for.
    /// Says which struct is written `[dyn]T`.
    pub fn set_dyn_array(&mut self, def: Option<DefId>) {
        self.types.set_dyn_array(def);
    }

    pub fn set_cell(&mut self, def: Option<DefId>) {
        self.types.set_cell(def);
    }

    pub fn types(&self) -> &TypeTable {
        &self.types
    }

    /// The id of `r#type` in this crate.
    pub fn intern(&mut self, r#type: Type) -> TypeId {
        self.types.intern(r#type)
    }

    pub fn insert(&mut self, def: DefId, item: Item) {
        self.items.insert(def, item);
    }

    pub fn insert_body(&mut self, def: DefId, body: Body) {
        self.bodies.insert(def, body);
    }

    pub fn body(&self, def: DefId) -> Option<&Body> {
        self.bodies.get(&def)
    }

    pub fn bodies(&self) -> impl Iterator<Item = (DefId, &Body)> {
        self.bodies.iter().map(|(def, body)| (*def, body))
    }

    pub(crate) fn items_by_def(&self) -> &BTreeMap<DefId, Item> {
        &self.items
    }

    pub fn insert_default(&mut self, def: DefId, position: usize, body: Body) {
        self.defaults.insert((def, position), body);
    }

    /// The default value of a parameter of a function or a field of a struct.
    pub fn default_value(&self, def: DefId, position: usize) -> Option<&Body> {
        self.defaults.get(&(def, position))
    }

    pub fn defaults(&self) -> impl Iterator<Item = (DefId, usize, &Body)> {
        self.defaults
            .iter()
            .map(|((def, position), body)| (*def, *position, body))
    }

    /// Records that the `main` of the crate returns `Res<none, error>`, with an `error` that shows.
    pub fn set_main_error(&mut self, error: TypeId) {
        self.main_error = Some(error);
    }

    pub fn main_error(&self) -> Option<TypeId> {
        self.main_error
    }

    pub fn insert_implementation(&mut self, implementation: Implementation) {
        self.implementations.push(implementation);
    }

    pub fn insert_template(&mut self, def: DefId) {
        self.templates.insert(def);
    }

    /// Whether `def` has no body of its own, only one for each instance.
    pub fn is_template(&self, def: DefId) -> bool {
        self.templates.contains(&def)
    }

    pub fn insert_instance(&mut self, instance: Instance) {
        self.instances.push(instance);
    }

    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// The id in this crate of the type that is `r#type` in `table`.
    pub fn import(&mut self, table: &TypeTable, r#type: TypeId) -> TypeId {
        let mut part = |part: TypeId| self.import(table, part);
        let imported = match table.get(r#type) {
            Type::Named { def, arguments } => Type::Named {
                def: *def,
                arguments: Arr::from_vec(arguments.iter().map(|it| part(*it)).collect()),
            },
            Type::Reference { mutable, inner } => Type::Reference {
                mutable: *mutable,
                inner: part(*inner),
            },
            Type::Pointer(inner) => Type::Pointer(part(*inner)),
            Type::Tuple(items) => {
                Type::Tuple(Arr::from_vec(items.iter().map(|it| part(*it)).collect()))
            }
            Type::Array { kind, element } => Type::Array {
                kind: *kind,
                element: part(*element),
            },
            Type::Counted { length, element } => Type::Counted {
                length: part(*length),
                element: part(*element),
            },
            Type::Opaque {
                function,
                arguments,
                associated,
            } => Type::Opaque {
                function: *function,
                arguments: Arr::from_vec(arguments.iter().map(|it| part(*it)).collect()),
                associated: Arr::from_vec(
                    associated
                        .iter()
                        .map(|&(def, r#type)| (def, part(r#type)))
                        .collect(),
                ),
            },
            Type::Dyn {
                r#trait,
                associated,
            } => Type::Dyn {
                r#trait: *r#trait,
                associated: Arr::from_vec(
                    associated
                        .iter()
                        .map(|&(def, r#type)| (def, part(r#type)))
                        .collect(),
                ),
            },
            other => other.clone(),
        };
        self.types.intern(imported)
    }

    pub fn set_hidden(&mut self, function: DefId, r#type: TypeId) {
        self.hidden.insert(function, r#type);
    }

    /// What `function`, whose result is `impl`, returns.
    pub fn hidden(&self, function: DefId) -> Option<TypeId> {
        self.hidden.get(&function).copied()
    }

    pub fn insert_query(&mut self, key: ConstKey, body: Body) {
        self.queries.push((key, body));
    }

    pub fn queries(&self) -> impl Iterator<Item = (&ConstKey, &Body)> {
        self.queries.iter().map(|(key, body)| (key, body))
    }

    pub fn insert_limit(&mut self, constant: DefId, span: Span) {
        self.limits.push((constant, span));
    }

    pub fn limits(&self) -> &[(DefId, Span)] {
        &self.limits
    }

    pub fn implementations(&self) -> &[Implementation] {
        &self.implementations
    }

    pub fn item(&self, def: DefId) -> Option<&Item> {
        self.items.get(&def)
    }

    pub fn insert_foreign(&mut self, def: DefId, item: Item) {
        self.foreign.insert(def, item);
    }

    /// What a named type holds, or the signature of a function: the item of this crate, or what was recorded
    /// of another's.
    pub fn shape(&self, def: DefId) -> Option<&Item> {
        self.items.get(&def).or_else(|| self.foreign.get(&def))
    }

    pub fn items(&self) -> impl Iterator<Item = (DefId, &Item)> {
        self.items.iter().map(|(def, item)| (*def, item))
    }
}
