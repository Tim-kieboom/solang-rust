//! The type of each item, and the [`Thir`] of a crate.

use std::collections::BTreeMap;

use ast::{AliasKind, CrateId, Mutable};
use collect::DefId;
use utils::collections::array::Arr;
use vocab::Ident;

use crate::{Body, Type, TypeId, TypeTable};

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Function(Signature),
    Struct(Struct),
    Alias(Alias),
    /// a `const`, with its type
    Global(TypeId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Signature {
    pub name: Ident,
    /// the names of the type parameters, those of the type head first; [`Type::Parameter`](crate::Type)
    /// counts into them
    pub generics: Arr<Ident>,
    /// the type a method or associated function is written on (`Point::`)
    pub receiver: Option<TypeId>,
    /// the type of `this`, for a method that takes it: the receiver or a reference to it
    pub this: Option<This>,
    pub parameters: Arr<Parameter>,
    pub return_type: TypeId,
    /// set for a function that is not written in sol
    pub foreign: Option<ast::Foreign>,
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
pub struct Field {
    pub name: Ident,
    pub r#type: TypeId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alias {
    pub alias: AliasKind,
    pub r#type: TypeId,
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
    /// the typed default values, by the function or struct and the position of the parameter or field
    defaults: BTreeMap<(DefId, usize), Body>,
}

impl Thir {
    pub fn new(krate: CrateId) -> Self {
        Self {
            krate,
            types: TypeTable::new(),
            items: BTreeMap::new(),
            foreign: BTreeMap::new(),
            bodies: BTreeMap::new(),
            defaults: BTreeMap::new(),
        }
    }

    pub fn krate(&self) -> CrateId {
        self.krate
    }

    /// The types that the ids in the items stand for.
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
