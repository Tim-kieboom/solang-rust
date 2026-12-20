use ast::{
    ArrayKind, TypeNode,
    Visibility::{Private, Pub, PubCrate, PubThis},
};
use collect::DefKind;
use tokenizer::token::internal_type::InternalType;
use utils::collections::shared_str::SharedStr;

use super::another_crate;
use super::lab::{
    Lab, Root, crates_of, first_crate, import_glob, import_items, standard, standard_with,
};
use crate::{Crates, Owner, ResolveFault, ResolveFaultKind, Resolver};

fn custom(name: &str) -> TypeNode {
    TypeNode::Custom(SharedStr::new(name))
}

fn primitive() -> TypeNode {
    TypeNode::Internal(InternalType::Int)
}

fn slice() -> TypeNode {
    TypeNode::Array {
        kind: ArrayKind::NoLen,
        lifetime: None,
        element: Box::new(TypeNode::Internal(InternalType::U8)),
    }
}

/// A `std` crate with the type `Text` in its prelude.
fn std_with_text() -> (collect::DefMap, collect::DefId) {
    let mut std = Lab::new(another_crate(), "std");
    std.package("src");
    let prelude = std.package("src/prelude");
    let file = std.file("src/prelude/prelude.sol");
    let text = std.define(DefKind::Struct, "Text", prelude, file, Pub);
    (std.finish(), text)
}

/// The methods a test adds are in `src/other.sol`, the root package, which imports nothing by itself.
fn attach(crates: &Crates, krate: ast::CrateId) -> (crate::Attached, Vec<ResolveFault>) {
    let mut faults = vec![];
    let attached = Resolver::new(crates).attach_members(krate, &mut faults);
    (attached, faults)
}

#[test]
fn a_crate_without_unattached_members_attaches_nothing() {
    let (crates, s) = standard(|_, _| {});

    let (attached, faults) = attach(&crates, s.krate);

    assert!(attached.attachments().is_empty());
    assert!(faults.is_empty());
}

#[test]
fn a_method_of_an_imported_type_of_another_package_is_attached() {
    let (crates, s, method) = standard_with(vec![], |lab, s| {
        lab.import(
            s.root,
            s.other,
            import_items(
                s.other,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("Point", None)],
            ),
        );
        lab.unattached(
            custom("Point"),
            "Point",
            DefKind::Method,
            "length",
            s.root,
            s.other,
            Pub,
        )
    });

    let (attached, faults) = attach(&crates, s.krate);

    assert!(faults.is_empty(), "{:?}", faults);
    assert_eq!(
        attached.members_of(&Owner::Definition(s.point_type)),
        [method]
    );
}

#[test]
fn a_cast_is_attached_like_a_method() {
    let (crates, s, cast) = standard_with(vec![], |lab, s| {
        lab.import(
            s.root,
            s.other,
            import_items(
                s.other,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("Point", None)],
            ),
        );
        lab.unattached(
            custom("Point"),
            "Point",
            DefKind::Cast,
            "This.",
            s.root,
            s.other,
            Pub,
        )
    });

    let (attached, _faults) = attach(&crates, s.krate);

    assert_eq!(
        attached.members_of(&Owner::Definition(s.point_type)),
        [cast]
    );
}

#[test]
fn a_glob_import_brings_the_receiver_in_as_well() {
    let (crates, s, method) = standard_with(vec![], |lab, s| {
        lab.import(
            s.root,
            s.other,
            import_glob(s.other, 1, Private, Root::Crate, &["shapes"]),
        );
        lab.unattached(
            custom("Shape"),
            "Shape",
            DefKind::Method,
            "sides",
            s.root,
            s.other,
            Pub,
        )
    });

    let (attached, _faults) = attach(&crates, s.krate);

    let shape = attached
        .attachments()
        .iter()
        .find(|attachment| attachment.member == method)
        .expect("attached");
    assert!(matches!(shape.owner, Owner::Definition(_)));
}

#[test]
fn a_generic_receiver_is_found_by_its_name() {
    let (crates, s, method) = standard_with(vec![], |lab, s| {
        lab.import(
            s.root,
            s.other,
            import_items(
                s.other,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("Point", None)],
            ),
        );
        lab.unattached(
            TypeNode::Generic {
                name: SharedStr::new("Point"),
                args: utils::collections::array::Arr::from_vec(vec![]),
            },
            "Point<int>",
            DefKind::Method,
            "length",
            s.root,
            s.other,
            Pub,
        )
    });

    let (attached, _faults) = attach(&crates, s.krate);

    assert_eq!(
        attached.members_of(&Owner::Definition(s.point_type)),
        [method]
    );
}

#[test]
fn members_of_one_owner_come_in_the_order_they_were_defined() {
    let (crates, s, (first, second)) = standard_with(vec![], |lab, s| {
        lab.import(
            s.root,
            s.other,
            import_items(
                s.other,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("Point", None)],
            ),
        );
        let first = lab.unattached(
            custom("Point"),
            "Point",
            DefKind::Method,
            "length",
            s.root,
            s.other,
            Pub,
        );
        let second = lab.unattached(
            custom("Point"),
            "Point",
            DefKind::Method,
            "scale",
            s.root,
            s.other,
            Pub,
        );
        (first, second)
    });

    let (attached, _faults) = attach(&crates, s.krate);

    assert_eq!(
        attached.members_of(&Owner::Definition(s.point_type)),
        [first, second]
    );
}

#[test]
fn a_type_that_is_not_imported_is_unresolved() {
    let (crates, s, _) = standard_with(vec![], |lab, s| {
        lab.unattached(
            custom("Point"),
            "Point",
            DefKind::Method,
            "length",
            s.root,
            s.other,
            Pub,
        )
    });

    let (attached, faults) = attach(&crates, s.krate);

    assert!(attached.attachments().is_empty());
    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::UnresolvedType { name } if &**name == "Point"
    ));
}

#[test]
fn a_type_that_exists_nowhere_is_unresolved() {
    let (crates, s, _) = standard_with(vec![], |lab, s| {
        lab.unattached(
            custom("Ghost"),
            "Ghost",
            DefKind::Method,
            "boo",
            s.root,
            s.other,
            Private,
        )
    });

    let (_attached, faults) = attach(&crates, s.krate);

    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::UnresolvedType { name } if &**name == "Ghost"
    ));
}

#[test]
fn a_function_is_no_type_to_attach_to() {
    let (crates, s, _) = standard_with(vec![], |lab, s| {
        lab.import(
            s.root,
            s.other,
            import_items(
                s.other,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("area", None)],
            ),
        );
        lab.unattached(
            custom("area"),
            "area",
            DefKind::Method,
            "boo",
            s.root,
            s.other,
            Pub,
        )
    });

    let (_attached, faults) = attach(&crates, s.krate);

    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::UnresolvedType { .. }
    ));
}

#[test]
fn the_fault_is_at_the_member() {
    let (crates, s, member) = standard_with(vec![], |lab, s| {
        lab.unattached(
            custom("Ghost"),
            "Ghost",
            DefKind::Method,
            "boo",
            s.root,
            s.other,
            Pub,
        )
    });

    let (_attached, faults) = attach(&crates, s.krate);

    let at = crates.definition(member).expect("defined").span;
    assert_eq!(faults[0].span, at);
}

#[test]
fn a_broken_import_of_the_receiver_is_the_fault() {
    let (crates, s, _) = standard_with(vec![], |lab, s| {
        lab.import(
            s.root,
            s.other,
            import_items(
                s.other,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("Point", Some("Nope"))],
            ),
        );
        lab.import(
            s.root,
            s.other,
            import_items(
                s.other,
                2,
                Private,
                Root::Crate,
                &["shapes"],
                &[("missing", Some("Wrong"))],
            ),
        );
        lab.unattached(
            custom("Wrong"),
            "Wrong",
            DefKind::Method,
            "boo",
            s.root,
            s.other,
            Pub,
        )
    });

    let (_attached, faults) = attach(&crates, s.krate);

    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::UnknownItem { name } if &**name == "missing"
    ));
}

// ---- types that are not the crate's: primitives, structural types, types of other crates ----

#[test]
fn a_public_method_of_a_primitive_in_a_user_crate_is_an_orphan() {
    let (crates, s, _) = standard_with(vec![], |lab, s| {
        lab.unattached(
            primitive(),
            "int",
            DefKind::Method,
            "double",
            s.root,
            s.other,
            Pub,
        )
    });

    let (attached, faults) = attach(&crates, s.krate);

    assert!(attached.attachments().is_empty());
    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::OrphanMethod { receiver } if &**receiver == "int"
    ));
}

#[test]
fn a_package_visible_method_of_a_primitive_is_an_orphan() {
    let (crates, s, _) = standard_with(vec![], |lab, s| {
        lab.unattached(
            primitive(),
            "int",
            DefKind::Method,
            "double",
            s.root,
            s.other,
            PubThis,
        )
    });

    let (_attached, faults) = attach(&crates, s.krate);

    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::OrphanMethod { .. }
    ));
}

#[test]
fn a_private_or_crate_visible_method_of_a_primitive_is_attached() {
    for visibility in [Private, PubCrate] {
        let (crates, s, method) = standard_with(vec![], |lab, s| {
            lab.unattached(
                primitive(),
                "int",
                DefKind::Method,
                "double",
                s.root,
                s.other,
                visibility,
            )
        });

        let (attached, faults) = attach(&crates, s.krate);

        assert!(faults.is_empty(), "{visibility:?}");
        assert_eq!(
            attached.members_of(&Owner::Primitive(InternalType::Int)),
            [method],
            "{visibility:?}"
        );
    }
}

#[test]
fn std_may_add_public_methods_to_primitives() {
    let mut std = Lab::new(first_crate(), "std");
    let root = std.package("src");
    let file = std.file("src/int.sol");
    let abs = std.unattached(primitive(), "int", DefKind::Method, "abs", root, file, Pub);
    let crates = crates_of(vec![std.finish()]);

    let (attached, faults) = attach(&crates, first_crate());

    assert!(faults.is_empty(), "{:?}", faults);
    assert_eq!(
        attached.members_of(&Owner::Primitive(InternalType::Int)),
        [abs]
    );
}

#[test]
fn a_structural_receiver_follows_the_same_rule() {
    let (crates, s, (public, private)) = standard_with(vec![], |lab, s| {
        let public = lab.unattached(
            slice(),
            "[]u8",
            DefKind::Method,
            "head",
            s.root,
            s.other,
            Pub,
        );
        let private = lab.unattached(
            slice(),
            "[]u8",
            DefKind::Method,
            "tail",
            s.root,
            s.other,
            Private,
        );
        (public, private)
    });

    let (attached, faults) = attach(&crates, s.krate);

    assert_eq!(faults.len(), 1);
    assert_eq!(
        faults[0].span,
        crates.definition(public).expect("defined").span
    );
    assert_eq!(
        attached.members_of(&Owner::Structural("[]u8".into())),
        [private]
    );
}

#[test]
fn a_public_method_of_a_type_of_another_crate_is_an_orphan() {
    let (std, text) = std_with_text();
    let (crates, s, _) = standard_with(vec![std], |lab, s| {
        lab.unattached(
            custom("Text"),
            "Text",
            DefKind::Method,
            "shout",
            s.root,
            s.other,
            Pub,
        )
    });

    let (attached, faults) = attach(&crates, s.krate);

    assert!(attached.attachments().is_empty());
    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::OrphanMethod { receiver } if &**receiver == "Text"
    ));
    let _ = text;
}

#[test]
fn a_private_method_of_a_type_of_another_crate_is_attached() {
    let (std, text) = std_with_text();
    let (crates, s, method) = standard_with(vec![std], |lab, s| {
        lab.unattached(
            custom("Text"),
            "Text",
            DefKind::Method,
            "shout",
            s.root,
            s.other,
            Private,
        )
    });

    let (attached, faults) = attach(&crates, s.krate);

    assert!(faults.is_empty(), "{:?}", faults);
    assert_eq!(attached.members_of(&Owner::Definition(text)), [method]);
}

#[test]
fn another_crates_members_are_not_attached_by_this_crate() {
    let mut std = Lab::new(another_crate(), "std");
    let root = std.package("src");
    let file = std.file("src/int.sol");
    std.unattached(primitive(), "int", DefKind::Method, "abs", root, file, Pub);
    let (crates, s, ()) = standard_with(vec![std.finish()], |_, _| {});

    let (attached, faults) = attach(&crates, s.krate);

    assert!(attached.attachments().is_empty());
    assert!(faults.is_empty());
}

#[test]
fn nothing_is_attached_to_an_unknown_crate() {
    let crates = Crates::new();

    let (attached, faults) = attach(&crates, first_crate());

    assert!(attached.attachments().is_empty());
    assert!(faults.is_empty());
}

#[test]
fn members_of_an_owner_without_members_are_empty() {
    let (crates, s) = standard(|_, _| {});

    let (attached, _faults) = attach(&crates, s.krate);

    assert!(
        attached
            .members_of(&Owner::Primitive(InternalType::Bool))
            .is_empty()
    );
}
