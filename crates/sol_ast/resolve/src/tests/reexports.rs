use ast::Visibility::{Private, Pub, PubCrate, PubThis};
use collect::{DefId, DefKind, PackageIndex, Viewer};
use utils::span::FileId;

use super::lab::{Lab, Root, crates_of, first_crate, import_glob, import_items, look_up};
use super::{a_third_crate, another_crate, line};
use crate::{Crates, Res, ResolveFaultKind, Slot};

/// A `lib` crate with a `parser` package whose `Parser` is `pub(crate)` in `parser/detail`, and an app crate
/// that imports from it. `reexport` writes the import in `parser/api.sol`.
pub(super) struct Library {
    pub(super) crates: Crates,
    pub(super) parser: DefId,
    pub(super) api: FileId,
    pub(super) app: Viewer,
}

pub(super) fn library(
    reexport: impl FnOnce(&mut Lab, PackageIndex, FileId, FileId),
    app_import: &[&str],
) -> Library {
    let mut lib = Lab::new(another_crate(), "lib");
    lib.package("src");
    let parser_package = lib.package("src/parser");
    let detail = lib.package("src/parser/detail");
    let api = lib.file("src/parser/api.sol");
    let core = lib.file("src/parser/detail/core.sol");
    let parser = lib.define(DefKind::Struct, "Parser", detail, core, PubCrate);
    reexport(&mut lib, parser_package, api, core);

    let mut app = Lab::new(first_crate(), "app");
    let root = app.package("src");
    let main = app.file("src/main.sol");
    app.import(
        root,
        main,
        import_items(
            main,
            1,
            Private,
            Root::External("lib"),
            app_import,
            &[("Parser", None)],
        ),
    );
    let viewer = app.viewer(root, main);

    Library {
        crates: crates_of(vec![lib.finish(), app.finish()]),
        parser,
        api,
        app: viewer,
    }
}

#[test]
fn a_re_export_publishes_a_crate_private_item_under_a_new_path() {
    let library = library(
        |lib, package, api, _| {
            lib.import(
                package,
                api,
                import_items(api, 1, Pub, Root::Local, &["detail"], &[("Parser", None)]),
            )
        },
        &["parser"],
    );

    let found = look_up(&library.crates, &library.app, Slot::Type, "Parser");

    assert_eq!(
        found.expect("resolves"),
        Some(Res::Definition(library.parser))
    );
}

#[test]
fn the_original_path_keeps_the_visibility_of_the_item() {
    let library = library(
        |lib, package, api, _| {
            lib.import(
                package,
                api,
                import_items(api, 1, Pub, Root::Local, &["detail"], &[("Parser", None)]),
            )
        },
        &["parser", "detail"],
    );

    let fault =
        look_up(&library.crates, &library.app, Slot::Type, "Parser").expect_err("pub(crate)");

    assert!(
        matches!(fault.kind, ResolveFaultKind::PrivateItem { ref name } if &**name == "Parser")
    );
}

#[test]
fn a_private_import_is_no_re_export() {
    let library = library(
        |lib, package, api, _| {
            lib.import(
                package,
                api,
                import_items(
                    api,
                    1,
                    Private,
                    Root::Local,
                    &["detail"],
                    &[("Parser", None)],
                ),
            )
        },
        &["parser"],
    );

    let fault =
        look_up(&library.crates, &library.app, Slot::Type, "Parser").expect_err("not exported");

    assert!(matches!(fault.kind, ResolveFaultKind::UnknownItem { .. }));
}

#[test]
fn a_pub_crate_re_export_is_hidden_from_other_crates() {
    let library = library(
        |lib, package, api, _| {
            lib.import(
                package,
                api,
                import_items(
                    api,
                    1,
                    PubCrate,
                    Root::Local,
                    &["detail"],
                    &[("Parser", None)],
                ),
            )
        },
        &["parser"],
    );

    let fault =
        look_up(&library.crates, &library.app, Slot::Type, "Parser").expect_err("crate only");

    assert!(matches!(fault.kind, ResolveFaultKind::PrivateItem { .. }));
}

#[test]
fn a_pub_this_re_export_is_seen_inside_its_package_only() {
    // the app crate is the library itself here: one crate, the import written in `parser/other.sol`
    let mut lab = Lab::new(first_crate(), "app");
    let root = lab.package("src");
    let parser_package = lab.package("src/parser");
    let detail = lab.package("src/parser/detail");
    let api = lab.file("src/parser/api.sol");
    let sibling = lab.file("src/parser/sibling.sol");
    let main = lab.file("src/main.sol");
    let core = lab.file("src/parser/detail/core.sol");
    let parser = lab.define(DefKind::Struct, "Parser", detail, core, PubCrate);
    lab.import(
        parser_package,
        api,
        import_items(
            api,
            1,
            PubThis,
            Root::Local,
            &["detail"],
            &[("Parser", None)],
        ),
    );
    lab.import(
        parser_package,
        sibling,
        import_items(
            sibling,
            1,
            Private,
            Root::Crate,
            &["parser"],
            &[("Parser", None)],
        ),
    );
    lab.import(
        root,
        main,
        import_items(
            main,
            1,
            Private,
            Root::Crate,
            &["parser"],
            &[("Parser", None)],
        ),
    );
    let from_sibling = lab.viewer(parser_package, sibling);
    let from_main = lab.viewer(root, main);
    let crates = crates_of(vec![lab.finish()]);

    let inside = look_up(&crates, &from_sibling, Slot::Type, "Parser");
    let outside = look_up(&crates, &from_main, Slot::Type, "Parser");

    assert_eq!(inside.expect("same package"), Some(Res::Definition(parser)));
    assert!(matches!(
        outside.expect_err("other package").kind,
        ResolveFaultKind::PrivateItem { .. }
    ));
}

#[test]
fn a_re_export_needs_an_item_the_importing_file_can_see() {
    let mut lab = Lab::new(first_crate(), "app");
    let root = lab.package("src");
    let parser_package = lab.package("src/parser");
    let detail = lab.package("src/parser/detail");
    let api = lab.file("src/parser/api.sol");
    let core = lab.file("src/parser/detail/core.sol");
    let main = lab.file("src/main.sol");
    lab.define(DefKind::Struct, "Secret", detail, core, Private);
    lab.import(
        parser_package,
        api,
        import_items(api, 3, Pub, Root::Local, &["detail"], &[("Secret", None)]),
    );
    lab.import(
        root,
        main,
        import_items(
            main,
            1,
            Private,
            Root::Crate,
            &["parser"],
            &[("Secret", None)],
        ),
    );
    let from_main = lab.viewer(root, main);
    let crates = crates_of(vec![lab.finish()]);

    let fault =
        look_up(&crates, &from_main, Slot::Type, "Secret").expect_err("private at the re-export");

    assert!(
        matches!(fault.kind, ResolveFaultKind::PrivateItem { ref name } if &**name == "Secret")
    );
    assert_eq!(fault.span, line(api, 3));
}

#[test]
fn a_glob_re_export_publishes_what_the_importing_file_sees() {
    let library = library(
        |lib, package, api, _| {
            lib.import(
                package,
                api,
                import_glob(api, 1, Pub, Root::Local, &["detail"]),
            )
        },
        &["parser"],
    );

    let found = look_up(&library.crates, &library.app, Slot::Type, "Parser");

    assert_eq!(
        found.expect("resolves"),
        Some(Res::Definition(library.parser))
    );
    let _ = library.api;
}

#[test]
fn a_re_export_may_itself_be_re_exported() {
    let mut lab = Lab::new(first_crate(), "app");
    let root = lab.package("src");
    let one = lab.package("src/one");
    let two = lab.package("src/two");
    let three = lab.package("src/three");
    let main = lab.file("src/main.sol");
    let one_file = lab.file("src/one/o.sol");
    let two_file = lab.file("src/two/t.sol");
    let three_file = lab.file("src/three/h.sol");
    let item = lab.define(DefKind::Function, "deep", three, three_file, PubCrate);
    lab.import(
        two,
        two_file,
        import_items(two_file, 1, Pub, Root::Crate, &["three"], &[("deep", None)]),
    );
    lab.import(
        one,
        one_file,
        import_items(one_file, 1, Pub, Root::Crate, &["two"], &[("deep", None)]),
    );
    lab.import(
        root,
        main,
        import_items(main, 1, Private, Root::Crate, &["one"], &[("deep", None)]),
    );
    let from_main = lab.viewer(root, main);
    let crates = crates_of(vec![lab.finish()]);

    let found = look_up(&crates, &from_main, Slot::Value, "deep");

    assert_eq!(found.expect("resolves"), Some(Res::Definition(item)));
}

#[test]
fn the_third_crate_helper_is_distinct() {
    assert_ne!(a_third_crate(), another_crate());
}
