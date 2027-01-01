//! `#[repr("u8")]` and the like (GRAMMAR 5.31): the size of the tag of an enum without an `as` type.

use typeck::TypeFaultTag;

use super::{printing::prints, typeck_items::compiled};
use crate::CompileFault;

#[test]
fn the_tag_of_an_enum_has_the_size_it_says() {
    prints(
        "import std.mem.sizeOf\n#[repr(\"u8\")]\nenum A(X, Y)\n#[repr(\"u16\")]\nenum B(X, Y)\n#[repr(\"u32\")]\nenum C(X, Y)\n#[repr(\"u64\")]\nenum D(X, Y)\n#[repr(\"u16\")]\nenum Alone(X)\npub main() {\n    println(sizeOf<A>())\n    println(sizeOf<B>())\n    println(sizeOf<C>())\n    println(sizeOf<D>())\n    println(sizeOf<Alone>())\n}",
        "1\n2\n4\n8\n2\n",
    );
}

#[test]
fn an_enum_with_a_wide_tag_is_matched() {
    prints(
        "#[repr(\"u64\")]\nenum E(Number(int), Small(u8), None_)\nshow(e E) int => match e {\n    .Number(n) => n,\n    .Small(_) => 2,\n    .None_ => 3,\n}\npub main() {\n    println(show(E.Number(1)))\n    println(show(E.Small(9)))\n    println(show(E.None_))\n}",
        "1\n2\n3\n",
    );
}

#[test]
fn a_representation_that_is_not_built_is_said_not_ignored() {
    let many: Vec<String> = (0..257).map(|number| format!("V{number}")).collect();
    for source in [
        format!("#[repr(\"u8\")]\nenum E({})", many.join(", ")),
        "#[repr(\"C\")]\nenum E(X, Y)".to_string(),
        "#[repr(\"u3\")]\nenum E(X, Y)".to_string(),
        "#[repr(\"C\")]\nstruct S(x u8, y u32)".to_string(),
        "#[repr(packed)]\nstruct S(x u8, y u32)".to_string(),
    ] {
        let (compiler, _) = compiled(&source);
        let faults: Vec<_> = compiler
            .faults()
            .iter()
            .map(|fault| match fault {
                CompileFault::Type(fault) => {
                    assert_eq!(fault.kind.tag(), TypeFaultTag::NotYetSupported, "{source}");
                }
                other => panic!("{other:?}\n{source}"),
            })
            .collect();
        assert_eq!(faults.len(), 1, "{source}");
    }
}
