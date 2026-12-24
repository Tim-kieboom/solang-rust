//! Every test runs on both targets: 64-bit and 32-bit.

use ast::{ArrayKind, Mutable};
use thir::{Thir, Type, TypeId, TypeTable};
use utils::collections::array::Arr;
use utils::ids::IdAlloc;
use vocab::{InternalType, PointerWidth, Target};

use crate::{Layout, LayoutError};

/// [`crate::layout_of`] for a type that names nothing.
fn layout_of(types: &TypeTable, target: Target, r#type: TypeId) -> Result<Layout, LayoutError> {
    let items = Thir::new(ast::CrateId::error());
    crate::layout_of(&items, types, target, r#type)
}

const WIDTHS: [(PointerWidth, u64); 2] = [(PointerWidth::Bits64, 8), (PointerWidth::Bits32, 4)];

fn target(pointer_width: PointerWidth) -> Target {
    Target {
        pointer_width,
        ..Target::default()
    }
}

fn primitive(types: &mut TypeTable, primitive: InternalType) -> TypeId {
    types.intern(Type::Primitive(primitive))
}

fn tuple(types: &mut TypeTable, items: &[TypeId]) -> TypeId {
    types.intern(Type::Tuple(Arr::from_vec(items.to_vec())))
}

fn array(types: &mut TypeTable, kind: ArrayKind, element: TypeId) -> TypeId {
    types.intern(Type::Array { kind, element })
}

fn reference(types: &mut TypeTable, inner: TypeId) -> TypeId {
    types.intern(Type::Reference {
        mutable: Mutable::Immut,
        inner,
    })
}

/// `r#type` has `size` and `align` on the target of `width`.
#[track_caller]
fn assert_size(types: &TypeTable, width: PointerWidth, r#type: TypeId, size: u64, align: u64) {
    let layout = layout_of(types, target(width), r#type).expect("a layout");
    assert_eq!((layout.size, layout.align), (size, align), "{width:?}");
}

#[test]
fn a_primitive_is_as_large_as_its_alignment() {
    use InternalType::*;
    let sizes = [
        (Bool, 1),
        (U8, 1),
        (I8, 1),
        (U16, 2),
        (I16, 2),
        (U32, 4),
        (I32, 4),
        (F32, 4),
        (Char, 4),
        (U64, 8),
        (I64, 8),
        (F64, 8),
        (U128, 16),
        (I128, 16),
    ];
    let mut types = TypeTable::new();
    for (kind, size) in sizes {
        let r#type = primitive(&mut types, kind);
        for (width, _) in WIDTHS {
            assert_size(&types, width, r#type, size, size);
        }
    }
}

#[test]
fn none_and_never_take_no_bytes() {
    let mut types = TypeTable::new();
    for kind in [InternalType::None, InternalType::Never] {
        let r#type = primitive(&mut types, kind);
        for (width, _) in WIDTHS {
            assert_size(&types, width, r#type, 0, 1);
        }
    }
    let empty = tuple(&mut types, &[]);
    for (width, _) in WIDTHS {
        assert_size(&types, width, empty, 0, 1);
    }
}

#[test]
fn int_uint_references_and_pointers_are_a_word() {
    let mut types = TypeTable::new();
    let int = primitive(&mut types, InternalType::Int);
    let uint = primitive(&mut types, InternalType::Uint);
    let byte = primitive(&mut types, InternalType::U8);
    let shared = reference(&mut types, byte);
    let pointer = types.intern(Type::Pointer(byte));
    for (width, word) in WIDTHS {
        for r#type in [int, uint, shared, pointer] {
            assert_size(&types, width, r#type, word, word);
        }
    }
}

#[test]
fn a_tuple_places_the_largest_alignment_first() {
    let mut types = TypeTable::new();
    let bool = primitive(&mut types, InternalType::Bool);
    let long = primitive(&mut types, InternalType::I64);
    let half = primitive(&mut types, InternalType::U16);
    let pair = tuple(&mut types, &[bool, long, bool, half]);
    for (width, _) in WIDTHS {
        let layout = layout_of(&types, target(width), pair).expect("a layout");
        assert_eq!((layout.size, layout.align), (16, 8), "{width:?}");
        // as written: fields of one alignment keep their order
        assert_eq!(&*layout.offsets, [10, 0, 11, 8], "{width:?}");
    }
}

#[test]
fn the_order_of_a_tuple_can_differ_between_targets() {
    let mut types = TypeTable::new();
    let word = primitive(&mut types, InternalType::Int);
    let long = primitive(&mut types, InternalType::I64);
    let pair = tuple(&mut types, &[word, long]);

    let wide = layout_of(&types, target(PointerWidth::Bits64), pair).expect("a layout");
    assert_eq!((wide.size, &*wide.offsets), (16, &[0, 8][..]));
    let narrow = layout_of(&types, target(PointerWidth::Bits32), pair).expect("a layout");
    assert_eq!((narrow.size, &*narrow.offsets), (16, &[8, 0][..]));
}

#[test]
fn a_fixed_array_repeats_its_element() {
    let mut types = TypeTable::new();
    let bool = primitive(&mut types, InternalType::Bool);
    let half = primitive(&mut types, InternalType::U16);
    let pair = tuple(&mut types, &[bool, half]);
    let pairs = array(&mut types, ArrayKind::Fixed(3), pair);
    let none = array(&mut types, ArrayKind::Fixed(0), half);
    for (width, _) in WIDTHS {
        assert_size(&types, width, pairs, 12, 2);
        assert_size(&types, width, none, 0, 2);
    }
}

#[test]
fn a_slice_is_a_pointer_and_a_length() {
    let mut types = TypeTable::new();
    let byte = primitive(&mut types, InternalType::U8);
    let unsized_slice = array(&mut types, ArrayKind::Unsized, byte);
    let fat = [
        array(&mut types, ArrayKind::NoLen, byte),
        array(&mut types, ArrayKind::RefSlice, byte),
        array(&mut types, ArrayKind::MutRefSlice, byte),
        reference(&mut types, unsized_slice),
        types.intern(Type::Pointer(unsized_slice)),
    ];
    let growable = array(&mut types, ArrayKind::Dynamic, byte);
    // a reference to a slice that owns its length is a word
    let thin = reference(&mut types, fat[0]);
    for (width, word) in WIDTHS {
        for r#type in fat {
            assert_size(&types, width, r#type, 2 * word, word);
        }
        assert_size(&types, width, growable, 3 * word, word);
        assert_size(&types, width, thin, word, word);
    }
}

#[test]
fn an_unsized_slice_has_no_layout_of_its_own() {
    let mut types = TypeTable::new();
    let byte = primitive(&mut types, InternalType::U8);
    let slice = array(&mut types, ArrayKind::Unsized, byte);
    let held = tuple(&mut types, &[byte, slice]);
    for (width, _) in WIDTHS {
        for r#type in [slice, held] {
            assert_eq!(
                layout_of(&types, target(width), r#type),
                Err(LayoutError::Unsized)
            );
        }
    }
}

#[test]
fn a_type_larger_than_the_target_can_address_is_too_large() {
    let mut types = TypeTable::new();
    let byte = primitive(&mut types, InternalType::U8);
    let word = primitive(&mut types, InternalType::U64);
    let half = array(&mut types, ArrayKind::Fixed(1 << 31), byte);
    let endless = array(&mut types, ArrayKind::Fixed(u64::MAX), word);
    assert_eq!(
        layout_of(&types, target(PointerWidth::Bits32), half),
        Err(LayoutError::TooLarge)
    );
    assert_size(&types, PointerWidth::Bits64, half, 1 << 31, 1);
    for (width, _) in WIDTHS {
        assert_eq!(
            layout_of(&types, target(width), endless),
            Err(LayoutError::TooLarge)
        );
    }
}

#[test]
fn a_wrong_type_has_no_layout() {
    let types = TypeTable::new();
    for (width, _) in WIDTHS {
        assert_eq!(
            layout_of(&types, target(width), TypeId::ERROR),
            Err(LayoutError::Unsupported)
        );
    }
}
