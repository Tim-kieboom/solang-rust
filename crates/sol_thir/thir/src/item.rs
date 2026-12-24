//! The type of each item, and the [`Thir`] of a crate.

use std::collections::BTreeMap;

use ast::{AliasKind, CrateId, Mutable};
use collect::DefId;
use utils::collections::array::Arr;
use vocab::Ident;

use crate::Type;

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Function(Signature),
    Struct(Struct),
    Alias(Alias),
    /// a `const`, with its type
    Global(Type),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Signature {
    pub name: Ident,
    /// the type a method or associated function is written on (`Point::`)
    pub receiver: Option<Type>,
    /// the type of `this`, for a method that takes it: the receiver or a reference to it
    pub this: Option<This>,
    pub parameters: Arr<Parameter>,
    pub return_type: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct This {
    /// `mut this`: the binding can be assigned
    pub mutable: Mutable,
    pub r#type: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: Ident,
    pub mutable: Mutable,
    pub r#type: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Struct {
    pub fields: Arr<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: Ident,
    pub r#type: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alias {
    pub alias: AliasKind,
    pub r#type: Type,
}

/// The typed items of one crate, in definition order.
#[derive(Debug, Clone)]
pub struct Thir {
    krate: CrateId,
    items: BTreeMap<DefId, Item>,
}

impl Thir {
    pub fn new(krate: CrateId) -> Self {
        Self {
            krate,
            items: BTreeMap::new(),
        }
    }

    pub fn krate(&self) -> CrateId {
        self.krate
    }

    pub fn insert(&mut self, def: DefId, item: Item) {
        self.items.insert(def, item);
    }

    pub fn item(&self, def: DefId) -> Option<&Item> {
        self.items.get(&def)
    }

    pub fn items(&self) -> impl Iterator<Item = (DefId, &Item)> {
        self.items.iter().map(|(def, item)| (*def, item))
    }
}
