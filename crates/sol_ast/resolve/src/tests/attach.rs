use ast::{
    ArrayKind, TypeNode, TypeNodeKind,
    Visibility::{Private, Pub, PubCrate, PubThis},
};
use collect::DefKind;
use utils::collections::shared_str::SharedStr;
use utils::span::Span;
use vocab::InternalType;

use super::another_crate;
use super::lab::{
    Lab, Root, crates_of, first_crate, import_glob, import_items, standard, standard_with,
};
use crate::{Crates, Owner, ResolveFault, ResolveFaultKind, ResolveFaultTag, Resolver};

fn custom(name: &str) -> TypeNode {
    TypeNodeKind::Custom(SharedStr::new(name)).at(Span::new_error())
}

fn primitive() -> TypeNode {
    TypeNodeKind::Internal(InternalType::Int).at(Span::new_error())
}

fn slice() -> TypeNode {
    TypeNodeKind::Array {
        kind: ArrayKind::NoLen,
        lifetime: None,
        element: Box::new(TypeNodeKind::Internal(InternalType::U8).at(Span::new_error())),
    }
    .at(Span::new_error())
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
        attached
            .members_of(&Owner::Definition(s.point_type))
            .collect::<Vec<_>>(),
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
        attached
            .members_of(&Owner::Definition(s.point_type))
            .collect::<Vec<_>>(),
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
            TypeNodeKind::Generic {
                name: SharedStr::new("Point"),
                args: utils::collections::array::Arr::from_vec(vec![]),
            }
            .at(Span::new_error()),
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
        attached
            .members_of(&Owner::Definition(s.point_type))
            .collect::<Vec<_>>(),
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
        attached
            .members_of(&Owner::Definition(s.point_type))
            .collect::<Vec<_>>(),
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
        ResolveFaultKind::UnresolvedType { name, .. } if &**name == "Point"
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
        ResolveFaultKind::UnresolvedType { name, .. } if &**name == "Ghost"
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

    assert!(faults[0].kind.tag() == ResolveFaultTag::UnresolvedType);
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

    let at = crates.definition(member).expect("defined").span();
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

    assert!(faults[0].kind.tag() == ResolveFaultTag::OrphanMethod);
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
            attached
                .members_of(&Owner::Primitive(InternalType::Int))
                .collect::<Vec<_>>(),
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
        attached
            .members_of(&Owner::Primitive(InternalType::Int))
            .collect::<Vec<_>>(),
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
        crates.definition(public).expect("defined").span()
    );
    assert_eq!(
        attached
            .members_of(&Owner::Structural("[]u8".into()))
            .collect::<Vec<_>>(),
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
    assert_eq!(
        attached
            .members_of(&Owner::Definition(text))
            .collect::<Vec<_>>(),
        [method]
    );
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
            .collect::<Vec<_>>()
            .is_empty()
    );
}

// ---- aliases (GRAMMAR 2.3, O148) ----

/// An app crate with `type Local := target` (plain or `distinct`) and one method on `Local`.
fn method_on_alias(
    target: TypeNode,
    distinct: bool,
    visibility: ast::Visibility,
    others: Vec<collect::DefMap>,
) -> (
    Crates,
    crate::scope::Slot,
    ast::CrateId,
    collect::DefId,
    collect::DefId,
) {
    let (crates, s, (alias, method)) = standard_with(others, |lab, s| {
        let alias = lab.alias("Local", target, distinct, s.root, s.other, Private);
        let method = lab.unattached(
            custom("Local"),
            "Local",
            DefKind::Method,
            "shout",
            s.root,
            s.other,
            visibility,
        );
        (alias, method)
    });
    (crates, crate::scope::Slot::Type, s.krate, alias, method)
}

#[test]
fn a_public_method_on_an_alias_of_a_foreign_type_is_an_orphan() {
    let (std, _) = std_with_text();
    let (crates, _, krate, _, _) = method_on_alias(custom("Text"), false, Pub, vec![std]);

    let (attached, faults) = attach(&crates, krate);

    assert!(attached.attachments().is_empty());
    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::OrphanMethod { receiver } if &**receiver == "Text"
    ));
}

#[test]
fn a_private_method_on_an_alias_of_a_foreign_type_is_attached_to_the_foreign_type() {
    let (std, text) = std_with_text();
    let (crates, _, krate, _, method) = method_on_alias(custom("Text"), false, Private, vec![std]);

    let (attached, faults) = attach(&crates, krate);

    assert!(faults.is_empty(), "{faults:?}");
    assert_eq!(
        attached
            .members_of(&Owner::Definition(text))
            .collect::<Vec<_>>(),
        [method]
    );
}

#[test]
fn a_public_method_on_a_distinct_type_is_attached_to_it() {
    let (std, _) = std_with_text();
    let (crates, _, krate, alias, method) = method_on_alias(custom("Text"), true, Pub, vec![std]);

    let (attached, faults) = attach(&crates, krate);

    assert!(faults.is_empty(), "{faults:?}");
    assert_eq!(
        attached
            .members_of(&Owner::Definition(alias))
            .collect::<Vec<_>>(),
        [method]
    );
}

#[test]
fn a_public_method_on_an_alias_of_a_primitive_is_an_orphan() {
    let (crates, _, krate, _, _) = method_on_alias(primitive(), false, Pub, vec![]);

    let (_, faults) = attach(&crates, krate);

    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::OrphanMethod { receiver } if &**receiver == "int"
    ));
}

#[test]
fn a_public_method_on_an_alias_of_a_type_of_this_crate_is_attached_to_that_type() {
    let (crates, s, (mine, method)) = standard_with(vec![], |lab, s| {
        let target = lab.define(DefKind::Struct, "Mine", s.root, s.other, Private);
        lab.alias("Alias", custom("Mine"), false, s.root, s.other, Private);
        let method = lab.unattached(
            custom("Alias"),
            "Alias",
            DefKind::Method,
            "go",
            s.root,
            s.other,
            Pub,
        );
        (target, method)
    });

    let (attached, faults) = attach(&crates, s.krate);

    assert!(faults.is_empty(), "{faults:?}");
    assert_eq!(
        attached
            .members_of(&Owner::Definition(mine))
            .collect::<Vec<_>>(),
        [method]
    );
}

#[test]
fn an_alias_of_an_alias_is_followed_to_the_end() {
    let (std, _) = std_with_text();
    let (crates, s, _) = standard_with(vec![std], |lab, s| {
        lab.alias("First", custom("Text"), false, s.root, s.other, Private);
        lab.alias("Second", custom("First"), false, s.root, s.other, Private);
        lab.unattached(
            custom("Second"),
            "Second",
            DefKind::Method,
            "shout",
            s.root,
            s.other,
            Pub,
        )
    });

    let (_, faults) = attach(&crates, s.krate);

    assert!(faults[0].kind.tag() == ResolveFaultTag::OrphanMethod);
}

#[test]
fn an_alias_that_leads_back_to_itself_is_unresolved_not_an_endless_loop() {
    let (crates, s, _) = standard_with(vec![], |lab, s| {
        lab.alias("A", custom("B"), false, s.root, s.other, Private);
        lab.alias("B", custom("A"), false, s.root, s.other, Private);
        lab.unattached(
            custom("A"),
            "A",
            DefKind::Method,
            "go",
            s.root,
            s.other,
            Private,
        )
    });

    let (_, faults) = attach(&crates, s.krate);

    assert!(faults[0].kind.tag() == ResolveFaultTag::UnresolvedType);
}

fn two_methods(first: &str, second: &str) -> Vec<ResolveFault> {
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
                &[("Point", None)],
            ),
        );
        for name in [first, second] {
            lab.unattached(
                custom("Point"),
                "Point",
                DefKind::Method,
                name,
                s.root,
                s.other,
                Pub,
            );
        }
    });

    attach(&crates, s.krate).1
}

#[test]
fn a_method_repeated_on_a_type_of_another_package_is_a_duplicate_item() {
    let faults = two_methods("length", "length");

    assert_eq!(faults.len(), 1, "{:?}", faults);
    assert_eq!(faults[0].kind.tag(), ResolveFaultTag::DuplicateItem);
}

#[test]
fn two_methods_with_different_names_on_a_type_of_another_package_are_fine() {
    assert!(two_methods("length", "width").is_empty());
}

#[test]
fn a_method_with_the_name_of_a_variant_of_a_type_of_another_package_is_a_duplicate_item() {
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
                &[("Shape", None)],
            ),
        );
        lab.unattached(
            custom("Shape"),
            "Shape",
            DefKind::Method,
            "Circle",
            s.root,
            s.other,
            Pub,
        );
    });

    let faults = attach(&crates, s.krate).1;

    assert_eq!(
        faults.len(),
        1,
        "{:?}",
        faults.iter().map(|f| f.kind.tag()).collect::<Vec<_>>()
    );
    assert_eq!(faults[0].kind.tag(), ResolveFaultTag::DuplicateItem);
}
