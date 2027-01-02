//! The layout of structs and `distinct` types (GRAMMAR 3.3, 5.31), on both targets. The types looked at are
//! those of the parameters of a function `f` in the source.

use faults::Faultable;
use layout::{
    Layout, LayoutError,
    LayoutFaultTag::{self, InfiniteSize, TypeTooLarge},
    layout_of,
    visualize::layout_to_code,
};
use thir::Item;

use super::typeck_items::{compiled, compiled_for};
use crate::{CompileFault, PointerWidth, Target};

const WIDTHS: [(PointerWidth, u64); 2] = [(PointerWidth::Bits64, 8), (PointerWidth::Bits32, 4)];

/// The layout of each parameter of `f` in `source`.
fn parameters(pointer_width: PointerWidth, source: &str) -> Vec<Result<Layout, LayoutError>> {
    let target = Target {
        pointer_width,
        ..Target::default()
    };
    let (compiler, krate) = compiled_for(target, &[(super::root_file(source), source)]);
    // a type without a layout is a fault of the layout stage, which some sources here are for
    assert!(
        compiler
            .faults()
            .iter()
            .all(|fault| matches!(fault, CompileFault::Layout(_))),
        "{source}"
    );
    let thir = compiler.crate_data(krate).expect("compiled").thir();
    let signature = thir
        .items()
        .find_map(|(_, item)| match item {
            Item::Function(signature) if signature.name.as_str() == "f" => Some(signature),
            _ => None,
        })
        .expect("a function `f`");
    signature
        .parameters
        .iter()
        .map(|parameter| layout_of(thir, thir.types(), target, parameter.r#type))
        .collect()
}

/// The parameters of `f` have these sizes and alignments.
#[track_caller]
fn assert_sizes(width: PointerWidth, source: &str, expected: &[(u64, u64)]) {
    let found: Vec<_> = parameters(width, source)
        .into_iter()
        .map(|layout| {
            let layout = layout.expect("a layout");
            (layout.size, layout.align)
        })
        .collect();
    assert_eq!(found, expected, "{width:?}\n{source}");
}

#[test]
fn a_struct_places_the_largest_alignment_first() {
    let source = "struct A(a bool, b int, c bool)\nf(a A) {}";
    for (width, size, offsets) in [
        (PointerWidth::Bits64, (16, 8), [8, 0, 9]),
        (PointerWidth::Bits32, (8, 4), [4, 0, 5]),
    ] {
        let layout = parameters(width, source).remove(0).expect("a layout");
        assert_eq!((layout.size, layout.align), size, "{width:?}");
        assert_eq!(&*layout.offsets, offsets, "{width:?}");
    }
}

#[test]
fn a_struct_holds_the_structs_of_its_fields() {
    let source =
        "struct Inner(a u16, b bool)\nstruct Outer(c bool, inner Inner, d u64)\nf(o Outer) {}";
    for (width, _) in WIDTHS {
        assert_sizes(width, source, &[(16, 8)]);
    }
}

#[test]
fn a_pointer_is_as_wide_as_a_c_pointer() {
    // GRAMMAR 5.31: whatever it points at; real FFI in the interpreter hands it to C as it is
    let source = "import std.ptr.Ptr\nstruct Big(a u64, b u64)\nf(byte Ptr<u8>, big Ptr<Big>) {}";
    for (width, word) in WIDTHS {
        assert_sizes(width, source, &[(word, word), (word, word)]);
    }
}

#[test]
fn a_distinct_type_is_laid_out_as_its_base() {
    let source = "type Id := distinct u32\ntype Pair := distinct (bool, u64)\ntype Name := distinct []u8\nf(id Id, pair Pair, name Name) {}";
    for (width, word) in WIDTHS {
        assert_sizes(width, source, &[(4, 4), (16, 8), (2 * word, word)]);
    }
}

/// A `&` to a fixed-length owner is the view of what it owns, a `&mut` refers to the owner (O188).
#[test]
fn a_shared_reference_to_an_owner_of_a_slice_is_a_pointer_and_a_length() {
    let source = "type Name := distinct []u8\ntype Text := distinct [dyn]u8\nf(a &Name, b &mut Name, c &Text) {}";
    for (width, word) in WIDTHS {
        let fat = (2 * word, word);
        assert_sizes(width, source, &[fat, (word, word), (word, word)]);
    }
}

#[test]
fn a_reference_to_a_struct_or_another_distinct_type_is_a_word() {
    let source = "struct A(x u8)\ntype Id := distinct u64\nf(a &A, b &mut A, c &Id) {}";
    for (width, word) in WIDTHS {
        assert_sizes(width, source, &[(word, word); 3]);
    }
}

#[test]
fn a_struct_may_hold_itself_behind_a_reference_or_in_a_slice() {
    let source = "struct A&(next &A&, all [dyn]A&, some []A&)\nf(a A&) {}";
    for (width, word) in WIDTHS {
        assert_sizes(width, source, &[(6 * word, word)]);
    }
}

#[test]
fn a_distinct_type_may_hold_itself_behind_a_reference() {
    let source = "type List := distinct (&List, u8)\nf(l List) {}";
    for (width, word) in WIDTHS {
        assert_sizes(width, source, &[(2 * word, word)]);
    }
}

#[test]
fn text_is_a_pointer_and_a_length() {
    let source = "f(a &str, b str, c StringBuilder, d &StringBuilder) {}";
    for (width, word) in WIDTHS {
        let fat = (2 * word, word);
        assert_sizes(width, source, &[fat, fat, (3 * word, word), (word, word)]);
    }
}

#[test]
fn a_string_literal_is_laid_out_without_its_type_being_written() {
    let (compiler, krate) = compiled("pub main() { _ := \"a\" }");
    let thir = compiler.crate_data(krate).expect("compiled").thir();
    let mut references = 0;
    for r#type in thir.types().ids() {
        if matches!(thir.types().get(r#type), thir::Type::Reference { .. }) {
            let layout = layout_of(thir, thir.types(), Target::default(), r#type);
            assert_eq!(layout.map(|layout| layout.size), Ok(16));
            references += 1;
        }
    }
    assert_eq!(references, 1);
}

#[test]
fn a_struct_of_std_is_laid_out_from_its_fields() {
    let source = "import std.http.Response\nimport std.time.Duration\nf(a Response, b &Response, c Duration) {}";
    for (width, word) in WIDTHS {
        // `Response(code u16, text str)`
        assert_sizes(width, source, &[(3 * word, word), (word, word), (16, 8)]);
    }
}

#[test]
fn a_distinct_type_of_std_is_laid_out_as_its_base() {
    let source =
        "import std.fmt.FmtError\nstruct Named(name str, valid bool)\nf(a FmtError, b Named) {}";
    for (width, word) in WIDTHS {
        assert_sizes(width, source, &[(0, 1), (3 * word, word)]);
    }
}

#[test]
fn a_reference_to_a_struct_of_std_is_a_word_whatever_it_holds() {
    let source = "import std.fmt.Formatter\nf(a &mut Formatter&) {}";
    for (width, word) in WIDTHS {
        assert_sizes(width, source, &[(word, word)]);
    }
}

#[test]
fn a_type_that_holds_itself_by_value_has_an_infinite_size() {
    let sources = [
        "struct A(next A)\nf(a A) {}",
        "struct A(b B)\nstruct B(a A)\nf(a A) {}",
        "struct A(all [2]A)\nf(a A) {}",
        "type A := distinct (A, u8)\nf(a A) {}",
    ];
    for source in sources {
        for (width, _) in WIDTHS {
            let layout = parameters(width, source).remove(0);
            assert!(
                matches!(layout, Err(LayoutError::InfiniteSize(_))),
                "{layout:?}\n{source}"
            );
        }
    }
}

#[test]
fn a_struct_that_is_used_often_is_laid_out_once() {
    // laid out again at each use this would take 2^64 steps
    let mut source = String::from("struct S0(a none)\n");
    for depth in 1..=64 {
        let inner = depth - 1;
        source.push_str(&format!("struct S{depth}(a S{inner}, b S{inner})\n"));
    }
    source.push_str("f(s S64) {}");
    for (width, _) in WIDTHS {
        assert_sizes(width, &source, &[(0, 1)]);
    }
}

/// The layout faults of `source` compiled for pointers of `pointer_width`.
pub(super) fn faults(pointer_width: PointerWidth, source: &str) -> Vec<LayoutFaultTag> {
    let target = Target {
        pointer_width,
        ..Target::default()
    };
    let (compiler, _) = compiled_for(target, &[(super::root_file(source), source)]);
    compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Layout(fault) => fault.kind().tag(),
            other => panic!("{other}\n{source}"),
        })
        .collect()
}

#[test]
fn the_compiler_reports_a_type_of_infinite_size_once_for_each_cycle() {
    for (source, expected) in [
        ("struct A(next A)", vec![InfiniteSize]),
        (
            "struct A(b B)\nstruct B(a A)\nstruct C(a A, b B)\nf(c C) {}",
            vec![InfiniteSize],
        ),
        (
            "struct A(a A)\nstruct B(b B)",
            vec![InfiniteSize, InfiniteSize],
        ),
        ("type A := distinct (A, u8)", vec![InfiniteSize]),
        ("struct A&(next &A&)", vec![]),
    ] {
        for (width, _) in WIDTHS {
            assert_eq!(faults(width, source), expected, "{width:?}\n{source}");
        }
    }
}

#[test]
fn the_compiler_reports_a_type_too_large_for_the_target() {
    for source in [
        "struct Big(a [1000000000000]u8)",
        "f(a [1000000000000]u8) {}",
    ] {
        assert_eq!(
            faults(PointerWidth::Bits32, source),
            [TypeTooLarge],
            "{source}"
        );
        assert_eq!(faults(PointerWidth::Bits64, source), [], "{source}");
    }
}

#[test]
fn layouts_are_printed_with_the_fields_where_they_are() {
    let (compiler, krate) = compiled(
        "struct A(a bool, b int)\ntype Id := distinct u32\nf(x &A, id Id, t (u8, u64)) {}",
    );
    let data = compiler.crate_data(krate).expect("compiled");
    let text = layout_to_code(data.layouts(), data.thir(), data.mir(), compiler.crates());
    // without the column the comments are lined up in
    let lines: Vec<String> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let text = lines.join("\n");
    for expected in [
        "struct A( // size 16, align 8\nb int, // 0\na bool, // 8\n)",
        "type Id := distinct u32 // size 4, align 4",
        "\n&A // size 8, align 8",
        "\n(u8, u64) // size 16, align 8, offsets 8, 0",
    ] {
        assert!(text.contains(expected), "missing `{expected}` in:\n{text}");
    }
}

#[test]
fn an_enum_has_a_small_tag_whose_padding_the_fields_use() {
    let (compiler, krate) = compiled(
        "enum Shape (Empty, Circle(int), Mixed(c int, a u8, b u16))\nenum One (Only(u32))\nf(s Shape, o One) {}",
    );
    let data = compiler.crate_data(krate).expect("compiled");
    let text = layout_to_code(data.layouts(), data.thir(), data.mir(), compiler.crates());
    let lines: Vec<String> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let text = lines.join("\n");
    for expected in [
        "enum Shape( // size 16, align 8\nEmpty,\nCircle(int), // 8\nMixed(int, u8, u16), // 8, 1, 2\n)",
        "enum One( // size 4, align 4\nOnly(u32), // 0\n)",
    ] {
        assert!(text.contains(expected), "missing `{expected}` in:\n{text}");
    }
}

#[test]
fn a_field_without_a_size_still_aligns_its_struct() {
    let source = "struct S(a u8, z [0]u32, b u16, n none)\nf(s S, z [0]u64) {}";
    for (width, _) in WIDTHS {
        assert_sizes(width, source, &[(4, 4), (0, 8)]);
    }
}

#[test]
fn the_c_types_are_laid_out_as_the_target_says() {
    let source = "import std.ffi.{CChar, CInt, CLong}\nstruct P(a CChar, b CLong)\nf(c CChar, i CInt, l CLong, p P) {}";
    for (width, word) in WIDTHS {
        assert_sizes(
            width,
            source,
            &[(1, 1), (4, 4), (word, word), (2 * word, word)],
        );
    }
}
