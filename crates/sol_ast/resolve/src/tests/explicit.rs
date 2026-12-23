use ast::Visibility::Private;
use collect::DefKind;

use super::lab::{Root, Standard, import_items, import_path, look_up, standard};
use super::line;
use crate::{Res, ResolveFaultKind, Slot};

fn definition(id: collect::DefId) -> Option<Res> {
    Some(Res::Definition(id))
}

#[test]
fn an_imported_item_is_found_in_the_file_that_imports_it() {
    let (crates, s) = standard(|lab, s| {
        let import = import_items(
            s.main,
            1,
            Private,
            Root::Crate,
            &["shapes"],
            &[("area", None)],
        );
        lab.import(s.root, s.main, import);
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "area");

    assert_eq!(found.expect("resolves"), definition(s.area));
}

#[test]
fn an_import_is_per_file() {
    let (crates, s) = standard(|lab, s| {
        let import = import_items(
            s.main,
            1,
            Private,
            Root::Crate,
            &["shapes"],
            &[("area", None)],
        );
        lab.import(s.root, s.main, import);
    });

    let found = look_up(&crates, &s.viewer_other(), Slot::Value, "area");

    assert_eq!(found.expect("resolves"), None);
}

#[test]
fn an_alias_replaces_the_name() {
    let (crates, s) = standard(|lab, s| {
        let import = import_items(
            s.main,
            1,
            Private,
            Root::Crate,
            &["shapes"],
            &[("area", Some("surface"))],
        );
        lab.import(s.root, s.main, import);
    });

    let by_alias = look_up(&crates, &s.viewer_main(), Slot::Value, "surface");
    let by_name = look_up(&crates, &s.viewer_main(), Slot::Value, "area");

    assert_eq!(by_alias.expect("resolves"), definition(s.area));
    assert_eq!(by_name.expect("resolves"), None);
}

#[test]
fn an_imported_name_binds_in_every_namespace_it_exists_in() {
    let (crates, s) = standard(|lab, s| {
        let import = import_items(
            s.main,
            1,
            Private,
            Root::Crate,
            &["shapes"],
            &[("Point", None)],
        );
        lab.import(s.root, s.main, import);
    });

    let of_type = look_up(&crates, &s.viewer_main(), Slot::Type, "Point");
    let of_value = look_up(&crates, &s.viewer_main(), Slot::Value, "Point");

    assert_eq!(of_type.expect("resolves"), definition(s.point_type));
    assert_eq!(of_value.expect("resolves"), definition(s.point_function));
}

#[test]
fn a_path_import_binds_an_item_by_its_last_name() {
    let (crates, s) = standard(|lab, s| {
        let import = import_path(s.main, 1, Private, Root::Crate, &["shapes", "area"], None);
        lab.import(s.root, s.main, import);
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "area");

    assert_eq!(found.expect("resolves"), definition(s.area));
}

#[test]
fn a_path_import_binds_a_package_as_a_package() {
    let (crates, s) = standard(|lab, s| {
        let import = import_path(s.main, 1, Private, Root::Crate, &["work", "queue"], None);
        lab.import(s.root, s.main, import);
    });

    let as_package = look_up(&crates, &s.viewer_main(), Slot::Package, "queue");
    let as_value = look_up(&crates, &s.viewer_main(), Slot::Value, "queue");

    let package = Res::Package {
        krate: s.krate,
        package: s.queue,
    };
    assert_eq!(as_package.expect("resolves"), Some(package));
    assert_eq!(as_value.expect("resolves"), None);
}

#[test]
fn a_path_import_with_an_alias_binds_the_alias() {
    let (crates, s) = standard(|lab, s| {
        let import = import_path(
            s.main,
            1,
            Private,
            Root::Crate,
            &["work", "queue"],
            Some("jobs"),
        );
        lab.import(s.root, s.main, import);
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Package, "jobs");

    let package = Res::Package {
        krate: s.krate,
        package: s.queue,
    };
    assert_eq!(found.expect("resolves"), Some(package));
}

#[test]
fn a_group_can_import_a_package_and_its_items() {
    // `shapes` has no packages of its own, so importing the package `net` cannot clash with one of its children
    let (crates, s) = standard(|lab, s| {
        let packages = import_items(s.a, 1, Private, Root::Crate, &[], &[("net", None)]);
        let items = import_items(s.a, 2, Private, Root::Crate, &["net"], &[("connect", None)]);
        lab.import(s.shapes, s.a, packages);
        lab.import(s.shapes, s.a, items);
    });

    let package = look_up(&crates, &s.viewer_a(), Slot::Package, "net");
    let item = look_up(&crates, &s.viewer_a(), Slot::Value, "connect");

    assert_eq!(
        package.expect("resolves"),
        Some(Res::Package {
            krate: s.krate,
            package: s.net
        })
    );
    assert_eq!(item.expect("resolves"), definition(s.connect));
}

#[test]
fn a_local_import_starts_at_the_package_of_the_file() {
    let (crates, s) = standard(|lab, s| {
        let import = import_items(s.b, 1, Private, Root::Local, &[], &[("area", None)]);
        lab.import(s.shapes, s.b, import);
    });

    let from_b = collect::Viewer {
        krate: s.krate,
        package: s.shapes,
        file: s.b,
    };
    let found = look_up(&crates, &from_b, Slot::Value, "area");

    assert_eq!(found.expect("resolves"), definition(s.area));
}

#[test]
fn a_local_import_reaches_a_child_package() {
    let (crates, s) = standard(|lab, s| {
        let import = import_items(
            s.main,
            1,
            Private,
            Root::Local,
            &["net"],
            &[("connect", None)],
        );
        lab.import(s.root, s.main, import);
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "connect");

    assert_eq!(found.expect("resolves"), definition(s.connect));
}

#[test]
fn a_definition_of_the_package_comes_before_an_import() {
    let (crates, s, own) = super::lab::standard_with(vec![], |lab, s| {
        let own = lab.define(DefKind::Function, "area", s.root, s.main, Private);
        let import = import_items(
            s.main,
            1,
            Private,
            Root::Crate,
            &["shapes"],
            &[("area", None)],
        );
        lab.import(s.root, s.main, import);
        own
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "area");

    assert_eq!(found.expect("resolves"), definition(own));
}

#[test]
fn importing_a_private_item_of_another_file_is_a_private_item() {
    let (crates, s) = standard(|lab, s| {
        let import = import_items(
            s.main,
            4,
            Private,
            Root::Crate,
            &["shapes"],
            &[("hidden", None)],
        );
        lab.import(s.root, s.main, import);
    });

    let fault = look_up(&crates, &s.viewer_main(), Slot::Value, "hidden").expect_err("private");

    assert!(
        matches!(fault.kind, ResolveFaultKind::PrivateItem { ref name } if &**name == "hidden")
    );
    assert_eq!(fault.span, line(s.main, 4));
    let _ = s.hidden;
}

#[test]
fn importing_a_missing_item_is_an_unknown_item() {
    let (crates, s) = standard(|lab, s| {
        let import = import_items(
            s.main,
            5,
            Private,
            Root::Crate,
            &["shapes"],
            &[("nothing", None)],
        );
        lab.import(s.root, s.main, import);
    });

    let fault = look_up(&crates, &s.viewer_main(), Slot::Value, "nothing").expect_err("missing");

    assert!(
        matches!(fault.kind, ResolveFaultKind::UnknownItem { ref name } if &**name == "nothing")
    );
    assert_eq!(fault.span, line(s.main, 5));
}

#[test]
fn importing_through_a_missing_package_is_an_unknown_package() {
    let (crates, s) = standard(|lab, s| {
        let import = import_items(
            s.main,
            6,
            Private,
            Root::Crate,
            &["nowhere"],
            &[("f", None)],
        );
        lab.import(s.root, s.main, import);
    });

    let fault = look_up(&crates, &s.viewer_main(), Slot::Value, "f").expect_err("missing");

    assert!(
        matches!(fault.kind, ResolveFaultKind::UnknownPackage { ref name } if &**name == "nowhere")
    );
}

#[test]
fn importing_from_a_crate_that_is_not_a_dependency_is_an_unknown_crate() {
    let (crates, s) = standard(|lab, s| {
        let import = import_items(
            s.main,
            7,
            Private,
            Root::External("serde"),
            &["json"],
            &[("parse", None)],
        );
        lab.import(s.root, s.main, import);
    });

    let fault =
        look_up(&crates, &s.viewer_main(), Slot::Value, "parse").expect_err("missing crate");

    assert!(
        matches!(fault.kind, ResolveFaultKind::UnknownCrate { ref name } if &**name == "serde")
    );
    assert_eq!(fault.span, line(s.main, 7));
}

#[test]
fn a_name_that_nothing_binds_is_none() {
    let (crates, s) = standard(|_, _| {});

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "whatever");

    assert_eq!(found.expect("resolves"), None);
    let _: &Standard = &s;
}
