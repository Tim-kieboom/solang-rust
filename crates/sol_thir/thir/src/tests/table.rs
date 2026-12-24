use vocab::InternalType;

use crate::{Type, TypeId, TypeTable};

#[test]
fn a_type_is_interned_once() {
    let mut table = TypeTable::new();
    let int = table.intern(Type::Primitive(InternalType::Int));
    let pointer = table.intern(Type::Pointer(int));

    assert_eq!(table.intern(Type::Primitive(InternalType::Int)), int);
    assert_eq!(table.intern(Type::Pointer(int)), pointer);
    assert_ne!(int, pointer);
    assert_eq!(table.get(pointer), &Type::Pointer(int));
}

#[test]
fn the_error_type_is_in_every_table() {
    let mut table = TypeTable::new();

    assert_eq!(table.get(TypeId::ERROR), &Type::Error);
    assert_eq!(table.intern(Type::Error), TypeId::ERROR);
}
