use ast::Visibility::{Private, Pub};
use utils::visualize::COMMENT_COLUMN;

use super::lab::{Root, import_glob, import_items, import_path, standard};
use crate::visualize::imports_to_code;

fn visualized(more: impl FnOnce(&mut super::lab::Lab, &super::lab::Standard)) -> String {
    let (crates, s) = standard(more);
    imports_to_code(&crates, s.krate, |file| format!("{file:?}"))
}

/// The code of every line that is an import, without the comment.
fn imports(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.contains("import "))
        .map(|line| line.split("  //").next().unwrap_or("").trim_end())
        .collect()
}

/// The comment of every line that is an import.
fn resolutions(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.contains("import "))
        .map(|line| line.split_once("// ").map_or("", |(_, comment)| comment))
        .collect()
}

#[test]
fn the_header_counts_the_imports() {
    let text = visualized(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_path(s.main, 1, Private, Root::Crate, &["net"], None),
        );
    });

    assert_eq!(text.lines().next(), Some("// crate app (1 imports)"));
}

#[test]
fn a_crate_without_imports_is_its_header() {
    let text = visualized(|_, _| {});

    assert_eq!(text, "// crate app (0 imports)\n");
}

#[test]
fn a_package_import_resolves_to_the_package() {
    let text = visualized(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_path(s.main, 1, Private, Root::Crate, &["net"], None),
        );
    });

    assert_eq!(imports(&text), ["import crate.net"]);
    assert_eq!(resolutions(&text), ["net = package app.net"]);
}

#[test]
fn a_name_shows_the_slots_it_is_found_in() {
    let text = visualized(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_items(
                s.main,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("Point", None), ("area", Some("size"))],
            ),
        );
    });

    assert_eq!(
        imports(&text),
        ["import crate.shapes.{Point, area as size}"]
    );
    assert_eq!(
        resolutions(&text),
        ["Point = type app.shapes.Point, value app.shapes.Point; size = value app.shapes.area"]
    );
}

#[test]
fn a_glob_shows_the_package_it_brings_in() {
    let text = visualized(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 1, Private, Root::Crate, &["shapes"]),
        );
    });

    assert_eq!(imports(&text), ["import crate.shapes.*"]);
    assert_eq!(resolutions(&text), ["* = package app.shapes"]);
}

#[test]
fn a_broken_name_shows_its_fault() {
    let text = visualized(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_items(
                s.main,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("nothing", None), ("area", None)],
            ),
        );
    });

    assert_eq!(
        resolutions(&text),
        ["nothing = error: there is no item `nothing` here; area = value app.shapes.area"]
    );
}

#[test]
fn a_private_name_shows_its_fault() {
    let text = visualized(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_items(
                s.main,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("hidden", None)],
            ),
        );
    });

    assert_eq!(
        resolutions(&text),
        ["hidden = error: `hidden` is private and cannot be used from here"]
    );
}

#[test]
fn a_broken_glob_shows_its_fault() {
    let text = visualized(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 1, Private, Root::Crate, &["nowhere"]),
        );
    });

    assert_eq!(
        resolutions(&text),
        ["* = error: there is no package `nowhere` here"]
    );
}

#[test]
fn a_re_export_keeps_its_visibility_in_the_code() {
    let text = visualized(|lab, s| {
        lab.import(
            s.net,
            s.n,
            import_path(s.n, 1, Pub, Root::Crate, &["shapes"], None),
        );
    });

    assert_eq!(imports(&text), ["pub import crate.shapes"]);
}

#[test]
fn imports_are_grouped_by_package_and_file() {
    let text = visualized(|lab, s| {
        lab.import(
            s.net,
            s.n,
            import_path(s.n, 1, Private, Root::Crate, &["shapes"], None),
        );
        lab.import(
            s.root,
            s.main,
            import_path(s.main, 2, Private, Root::Crate, &["net"], None),
        );
        lab.import(
            s.root,
            s.other,
            import_path(s.other, 3, Private, Root::Crate, &["shapes"], None),
        );
    });

    let headers: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("// package") || line.starts_with("// file"))
        .collect();
    assert_eq!(headers.len(), 5, "{text}");
    assert!(
        headers[0].starts_with("// package src (root)"),
        "{headers:?}"
    );
    assert!(headers[1].starts_with("// file"));
    assert!(headers[2].starts_with("// file"));
    assert!(headers[3].starts_with("// package src/net"), "{headers:?}");
    assert!(headers[4].starts_with("// file"));
}

#[test]
fn the_comments_start_at_the_shared_column() {
    let text = visualized(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_path(s.main, 1, Private, Root::Crate, &["net"], None),
        );
    });

    let line = text
        .lines()
        .find(|line| line.starts_with("import"))
        .expect("the import is printed");
    assert_eq!(line.find("//"), Some(COMMENT_COLUMN));
}

#[test]
fn printing_twice_gives_the_same_text() {
    let build = |lab: &mut super::lab::Lab, s: &super::lab::Standard| {
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 1, Private, Root::Crate, &["shapes"]),
        );
    };

    assert_eq!(visualized(build), visualized(build));
}
