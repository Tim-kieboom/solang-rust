//! Every type of a crate once: equal types have equal ids, so comparing and hashing a type is comparing a
//! number. A type holds the ids of the types inside it, so an id is read through its table.

use utils::{
    collections::bimap::BiMap,
    ids::{IdAlloc, IdGenerator},
    impl_sol_ids,
};

use crate::Type;

impl_sol_ids!(
    /// A type of a [`TypeTable`]. [`TypeId::ERROR`] is [`Type::Error`] in every table.
    TypeId
);

#[derive(Debug, Clone)]
pub struct TypeTable {
    types: BiMap<TypeId, Type>,
    ids: IdGenerator<TypeId>,
}

impl TypeTable {
    pub fn new() -> Self {
        let mut types = BiMap::new();
        types.force_insert(TypeId::error(), Type::Error);
        Self {
            types,
            ids: IdGenerator::new(),
        }
    }

    /// The id of `r#type`, a new one the first time it is asked for.
    pub fn intern(&mut self, r#type: Type) -> TypeId {
        self.types.insert(&mut self.ids, r#type)
    }

    /// # Panics
    /// For an id of another table.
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
