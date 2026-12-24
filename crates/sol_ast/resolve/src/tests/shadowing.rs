//! A method of this crate that has the name of a method `std` already has for the same type: this crate's wins,
//! and a warning says so at the declaration.

use ast::{
    TypeNode, TypeNodeKind,
    Visibility::{Private, Pub},
};
use collect::{DefId, DefKind, DefMap};
use faults::FaultMode;
use utils::collections::shared_str::SharedStr;
use utils::span::Span;
use vocab::InternalType;

use super::another_crate;
use super::lab::{Lab, crates_of, standard_with};
use crate::{Crates, Owner, ResolveFault, ResolveFaultKind, Resolver};

fn primitive(which: InternalType) -> TypeNode {
    TypeNodeKind::Internal(which).at(Span::new_error())
}

fn custom(name: &str) -> TypeNode {
    TypeNodeKind::Custom(SharedStr::new(name)).at(Span::new_error())
}

/// `std` with the public methods `names` on `int`, and the type `Text` with the method `trim`.
fn standard_library(int_methods: &[&str]) -> DefMap {
    let mut std = Lab::new(another_crate(), "std");
    std.package("src");
    let prelude = std.package("src/prelude");
    let file = std.file("src/prelude/prelude.sol");
    for name in int_methods {
        std.unattached(
            primitive(InternalType::Int),
            "int",
            DefKind::Method,
            name,
            prelude,
            file,
            Pub,
        );
    }
    let text = std.define(DefKind::Struct, "Text", prelude, file, Pub);
    std.member(text, DefKind::Method, "trim", prelude, file);
    std.finish()
}

/// The app crate with a private method `name` on `receiver`, next to `std`. Returns what attaching it says.
fn attach_one(
    std: DefMap,
    receiver: TypeNode,
    text: &str,
    name: &str,
) -> (Crates, crate::Attached, Vec<ResolveFault>, DefId) {
    let (crates, s, method) = standard_with(vec![std], |lab, s| {
        lab.unattached(
            receiver,
            text,
            DefKind::Method,
            name,
            s.root,
            s.other,
            Private,
        )
    });
    let mut faults = vec![];
    let attached = Resolver::new(&crates).attach_members(s.krate, &mut faults);
    (crates, attached, faults, method)
}

#[test]
fn a_method_with_the_name_of_a_standard_method_is_a_warning() {
    let (_, attached, faults, method) = attach_one(
        standard_library(&["abs"]),
        primitive(InternalType::Int),
        "int",
        "abs",
    );

    assert_eq!(faults.len(), 1, "{faults:?}");
    assert_eq!(faults[0].mode, FaultMode::Warning);
    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::ShadowsStandardMethod { receiver, name }
            if &**receiver == "int" && &**name == "abs"
    ));
    assert_eq!(
        attached
            .members_of(&Owner::Primitive(InternalType::Int))
            .collect::<Vec<_>>(),
        [method],
        "the method of the crate wins, it is still attached"
    );
}

#[test]
fn the_warning_is_at_the_declaration() {
    let (crates, _, faults, method) = attach_one(
        standard_library(&["abs"]),
        primitive(InternalType::Int),
        "int",
        "abs",
    );

    let declared = crates.definition(method).expect("defined").span();
    assert_eq!(faults[0].span, declared);
}

#[test]
fn another_name_is_no_warning() {
    let (_, _, faults, _) = attach_one(
        standard_library(&["abs"]),
        primitive(InternalType::Int),
        "int",
        "double",
    );

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn the_same_name_on_another_type_is_no_warning() {
    let (_, _, faults, _) = attach_one(
        standard_library(&["abs"]),
        primitive(InternalType::U8),
        "u8",
        "abs",
    );

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_method_of_a_standard_type_is_checked_against_its_own_methods() {
    let (_, _, faults, _) = attach_one(standard_library(&[]), custom("Text"), "Text", "trim");

    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::ShadowsStandardMethod { receiver, name }
            if &**receiver == "Text" && &**name == "trim"
    ));
}

#[test]
fn a_method_of_a_standard_type_with_a_new_name_is_no_warning() {
    let (_, _, faults, _) = attach_one(standard_library(&[]), custom("Text"), "Text", "shout");

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_warning_is_no_reason_to_leave_the_method_out() {
    let (_, attached, faults, _) = attach_one(
        standard_library(&["abs"]),
        primitive(InternalType::Int),
        "int",
        "abs",
    );

    assert!(faults.iter().all(|fault| fault.mode == FaultMode::Warning));
    assert_eq!(attached.attachments().len(), 1);
}

#[test]
fn std_does_not_warn_about_itself() {
    let mut std = Lab::new(another_crate(), "std");
    let root = std.package("src");
    let file = std.file("src/int.sol");
    std.unattached(
        primitive(InternalType::Int),
        "int",
        DefKind::Method,
        "abs",
        root,
        file,
        Pub,
    );
    let std_id = another_crate();
    let crates = crates_of(vec![std.finish()]);

    let mut faults: Vec<ResolveFault> = vec![];
    Resolver::new(&crates).attach_members(std_id, &mut faults);

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn without_std_there_is_nothing_to_shadow() {
    let (crates, s, _) = standard_with(vec![], |lab, s| {
        lab.unattached(
            primitive(InternalType::Int),
            "int",
            DefKind::Method,
            "abs",
            s.root,
            s.other,
            Private,
        )
    });

    let mut faults: Vec<ResolveFault> = vec![];
    Resolver::new(&crates).attach_members(s.krate, &mut faults);

    assert!(faults.is_empty(), "{faults:?}");
}
