//! Every type of a crate once: equal types have equal ids, so comparing and hashing a type is comparing a
//! number. A type holds the ids of the types inside it, so an id is read through its table.

use collect::DefId;
use utils::{
    collections::bimap::BiMap,
    ids::{IdAlloc, IdGenerator},
    impl_sol_ids,
};

use crate::Type;
use ast::ArrayKind;

impl_sol_ids!(
    /// A type of a [`TypeTable`]. [`TypeId::ERROR`] is [`Type::Error`] in every table.
    TypeId
);

#[derive(Debug, Clone)]
pub struct TypeTable {
    types: BiMap<TypeId, Type>,
    ids: IdGenerator<TypeId>,
    /// the struct of `std` that is written `[dyn]T`
    dyn_array: Option<DefId>,
    /// the struct of `std` that is changed through a `&`
    cell: Option<DefId>,
}

impl TypeTable {
    pub fn new() -> Self {
        let mut types = BiMap::new();
        types.force_insert(TypeId::error(), Type::Error);
        Self {
            types,
            ids: IdGenerator::new(),
            dyn_array: None,
            cell: None,
        }
    }

    pub fn dyn_array(&self) -> Option<DefId> {
        self.dyn_array
    }

    pub fn set_dyn_array(&mut self, def: Option<DefId>) {
        self.dyn_array = def;
    }

    pub fn cell(&self) -> Option<DefId> {
        self.cell
    }

    pub fn set_cell(&mut self, def: Option<DefId>) {
        self.cell = def;
    }

    /// The id of `r#type`, a new one the first time it is asked for.
    pub fn intern(&mut self, r#type: Type) -> TypeId {
        // a `[N]T` whose `N` is known by now is the array of that length
        let r#type = match r#type {
            Type::Counted { length, element } => match *self.get(length) {
                Type::Length(length) => Type::Array {
                    kind: ArrayKind::Fixed(length),
                    element,
                },
                _ => Type::Counted { length, element },
            },
            other => other,
        };
        self.types.insert(&mut self.ids, r#type)
    }

    /// Every type of the table, [`TypeId::ERROR`] first.
    pub fn ids(&self) -> impl Iterator<Item = TypeId> {
        self.types.entries().map(|(id, _)| id)
    }

    /// # Panics
    /// For an id of another table.
    /// Whether the type names a type parameter, so that it is concrete only in an instance.
    pub fn has_parameter(&self, id: TypeId) -> bool {
        let part = |id: &TypeId| self.has_parameter(*id);
        match self.get(id) {
            Type::Parameter { .. } => true,
            Type::Named { arguments, .. } => arguments.iter().any(part),
            Type::Reference { inner, .. } => part(inner),
            Type::Pointer(inner) => part(inner),
            Type::Tuple(items) => items.iter().any(part),
            Type::Array { element, .. } => part(element),
            Type::Counted { .. } => true,
            Type::Associated { base, .. } => part(base),
            Type::Dyn { associated, .. } => associated.iter().any(|(_, it)| part(it)),
            Type::Opaque {
                arguments,
                associated,
                ..
            } => arguments.iter().any(part) || associated.iter().any(|(_, it)| part(it)),
            Type::Primitive(_) | Type::Length(_) | Type::Limited { .. } | Type::Error => false,
        }
    }

    pub fn get(&self, id: TypeId) -> &Type {
        self.types
            .get_value(id)
            .expect("a type id is read through the table that made it")
    }
}

impl Default for TypeTable {
    fn default() -> Self {
        Self::new()
    }
}
