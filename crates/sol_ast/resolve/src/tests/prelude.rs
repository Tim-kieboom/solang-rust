use ast::Visibility::{Private, Pub};
use collect::DefKind;

use super::lab::{Lab, Root, crates_of, first_crate, import_items, look_up, standard_with};
use super::{another_crate, line};
use crate::{Res, Slot};

/// A `std` crate: `prelude` defines `max` and re-exports `swap` of `mem`; `io` is a package that does not import
/// the prelude by hand.
fn std_map() -> (
    collect::DefMap,
    collect::DefId,
    collect::DefId,
    collect::Viewer,
    collect::Viewer,
) {
    let mut std = Lab::new(another_crate(), "std");
    std.package("src");
    let prelude = std.package("src/prelude");
    let mem = std.package("src/mem");
    let io = std.package("src/io");
    let prelude_file = std.file("src/prelude/prelude.sol");
    let mem_file = std.file("src/mem/mem.sol");
    let io_file = std.file("src/io/io.sol");
    let max = std.define(DefKind::Function, "max", prelude, prelude_file, Pub);
    let swap = std.define(DefKind::Function, "swap", mem, mem_file, Pub);
    std.import(
        prelude,
        prelude_file,
        import_items(
            prelude_file,
            1,
            Pub,
            Root::Crate,
            &["mem"],
            &[("swap", None)],
        ),
    );
    let in_io = std.viewer(io, io_file);
    let in_prelude = std.viewer(prelude, prelude_file);
    (std.finish(), max, swap, in_io, in_prelude)
}

#[test]
fn a_prelude_name_needs_no_import() {
    let (std, max, swap, _, _) = std_map();
    let (crates, s, ()) = standard_with(vec![std], |_, _| {});

    let direct = look_up(&crates, &s.viewer_main(), Slot::Value, "max");
    let re_exported = look_up(&crates, &s.viewer_main(), Slot::Value, "swap");

    assert_eq!(direct.expect("resolves"), Some(Res::Definition(max)));
    assert_eq!(re_exported.expect("resolves"), Some(Res::Definition(swap)));
}

#[test]
fn std_sees_its_own_prelude() {
    let (std, max, _, in_io, _) = std_map();
    let crates = crates_of(vec![std]);

    let found = look_up(&crates, &in_io, Slot::Value, "max");

    assert_eq!(found.expect("resolves"), Some(Res::Definition(max)));
}

#[test]
fn a_definition_of_the_package_shadows_the_prelude() {
    let (std, _, _, _, _) = std_map();
    let (crates, s, own) = standard_with(vec![std], |lab, s| {
        lab.define(DefKind::Function, "max", s.root, s.main, Private)
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "max");

    assert_eq!(found.expect("resolves"), Some(Res::Definition(own)));
}

#[test]
fn an_import_shadows_the_prelude() {
    let (std, _, _, _, _) = std_map();
    let (crates, s, ()) = standard_with(vec![std], |lab, s| {
        let import = import_items(
            s.main,
            1,
            Private,
            Root::Crate,
            &["shapes"],
            &[("area", Some("max"))],
        );
        lab.import(s.root, s.main, import);
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "max");

    assert_eq!(found.expect("resolves"), Some(Res::Definition(s.area)));
}

#[test]
fn the_prelude_is_reachable_by_an_explicit_import_when_a_local_shadows_it() {
    let (std, max, _, _, _) = std_map();
    let (crates, s, own) = standard_with(vec![std], |lab, s| {
        let own = lab.define(DefKind::Function, "max", s.root, s.main, Private);
        let import = import_items(
            s.main,
            2,
            Private,
            Root::External("std"),
            &["prelude"],
            &[("max", Some("primitiveMax"))],
        );
        lab.import(s.root, s.main, import);
        own
    });

    let local = look_up(&crates, &s.viewer_main(), Slot::Value, "max");
    let explicit = look_up(&crates, &s.viewer_main(), Slot::Value, "primitiveMax");

    assert_eq!(local.expect("resolves"), Some(Res::Definition(own)));
    assert_eq!(explicit.expect("resolves"), Some(Res::Definition(max)));
}

#[test]
fn without_a_std_crate_there_is_no_prelude() {
    let (crates, s, ()) = standard_with(vec![], |_, _| {});

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "max");

    assert_eq!(found.expect("resolves"), None);
    let _ = (first_crate(), line(s.main, 1));
}
