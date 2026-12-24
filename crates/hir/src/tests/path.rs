use vocab::InternalType;

use super::{ident, owners, span};
use crate::{LanguageItem, LocalId, Path, Resolution, TailSegment};
use utils::collections::array::Arr;

#[test]
fn a_path_without_a_tail_is_resolved_unless_it_is_an_error() {
    let owners = owners();
    assert!(Path::new(Resolution::Definition(owners.first), span()).is_resolved());
    assert!(Path::new(Resolution::Primitive(InternalType::Int), span()).is_resolved());
    assert!(Path::new(Resolution::Language(LanguageItem::Option), span()).is_resolved());
    assert!(!Path::error(span()).is_resolved());
}

#[test]
fn a_type_relative_tail_leaves_the_path_to_typeck() {
    let owners = owners();
    let mut path = Path::new(Resolution::Definition(owners.first), span());
    path.tail = Arr::from_array([TailSegment {
        name: ident("make"),
        generics: Arr::new(),
    }]);
    assert!(!path.is_resolved());
}

#[test]
fn locals_and_captures_are_variables_and_definitions_are_not() {
    let owners = owners();
    let mut ids = utils::ids::IdGenerator::<LocalId>::new();
    let local = ids.alloc();

    assert!(Path::new(Resolution::Local(local), span()).is_variable());
    assert!(Path::new(Resolution::Capture(0), span()).is_variable());
    assert!(!Path::new(Resolution::Definition(owners.second), span()).is_variable());
    assert!(!Path::new(Resolution::ThisValue, span()).is_variable());
}
