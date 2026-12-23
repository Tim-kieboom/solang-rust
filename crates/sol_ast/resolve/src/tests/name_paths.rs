use ast::Visibility::{Private, Pub};

use super::lab::{Root, import_items, import_path, standard, standard_with};
use super::reexports::library;
use super::{line, raw_path};
use crate::{PathRoot, Res, ResolveFaultKind, Resolver};
use collect::Namespace;

fn resolve(
    crates: &crate::Crates,
    from: collect::Viewer,
    root: PathRoot,
    names: &[&str],
    last: Namespace,
) -> Result<crate::ResolvedPath, crate::ResolveFault> {
    let path = raw_path(from.file, root, names);
    Resolver::new(crates).resolve_path(&from, &path, last)
}

fn tail(path: &crate::ResolvedPath) -> Vec<String> {
    path.tail
        .iter()
        .map(|segment| segment.name.to_string())
        .collect()
}

#[test]
fn an_imported_type_starts_a_path() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_items(
                s.main,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("Shape", None)],
            ),
        );
    });

    let resolved = resolve(
        &crates,
        s.viewer_main(),
        PathRoot::Name,
        &["Shape", "Circle"],
        Namespace::Value,
    );

    assert_eq!(resolved.expect("resolves").res, Res::Definition(s.circle));
}

#[test]
fn an_imported_package_starts_a_path() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_path(s.main, 1, Private, Root::Crate, &["work", "queue"], None),
        );
    });

    let resolved = resolve(
        &crates,
        s.viewer_main(),
        PathRoot::Name,
        &["queue", "push"],
        Namespace::Value,
    );

    assert_eq!(resolved.expect("resolves").res, Res::Definition(s.push));
}

#[test]
fn a_name_alone_is_looked_up_in_the_namespace_asked_for() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_items(
                s.main,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("Point", None)],
            ),
        );
    });

    let of_type = resolve(
        &crates,
        s.viewer_main(),
        PathRoot::Name,
        &["Point"],
        Namespace::Type,
    );
    let of_value = resolve(
        &crates,
        s.viewer_main(),
        PathRoot::Name,
        &["Point"],
        Namespace::Value,
    );

    assert_eq!(
        of_type.expect("resolves").res,
        Res::Definition(s.point_type)
    );
    assert_eq!(
        of_value.expect("resolves").res,
        Res::Definition(s.point_function)
    );
}

#[test]
fn what_cannot_be_decided_stays_as_the_tail() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_items(
                s.main,
                1,
                Private,
                Root::Crate,
                &["shapes"],
                &[("Point", None)],
            ),
        );
    });

    let resolved = resolve(
        &crates,
        s.viewer_main(),
        PathRoot::Name,
        &["Point", "origin"],
        Namespace::Value,
    )
    .expect("resolves");

    assert_eq!(resolved.res, Res::Definition(s.point_type));
    assert_eq!(tail(&resolved), ["origin"]);
}

#[test]
fn a_package_without_an_import_is_an_unknown_name() {
    let (crates, s) = standard(|_, _| {});
    let from = s.viewer_main();

    let fault = resolve(
        &crates,
        from,
        PathRoot::Name,
        &["shapes", "area"],
        Namespace::Value,
    )
    .expect_err("a bare name is never a package");

    assert!(
        matches!(fault.kind, ResolveFaultKind::UnknownName { ref name } if &**name == "shapes")
    );
    assert_eq!(fault.span, line(from.file, 1));
}

#[test]
fn a_definition_of_the_package_starts_a_path() {
    let (crates, s, own) = standard_with(vec![], |lab, s| {
        lab.define(collect::DefKind::Struct, "Local", s.root, s.main, Pub)
    });

    let resolved = resolve(
        &crates,
        s.viewer_main(),
        PathRoot::Name,
        &["Local"],
        Namespace::Type,
    );

    assert_eq!(resolved.expect("resolves").res, Res::Definition(own));
}

#[test]
fn a_full_path_follows_a_re_export() {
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

    let resolved = resolve(
        &library.crates,
        library.app,
        PathRoot::Extern,
        &["lib", "parser", "Parser"],
        Namespace::Type,
    );

    assert_eq!(
        resolved.expect("resolves").res,
        Res::Definition(library.parser)
    );
}

#[test]
fn a_child_package_is_a_name_only_in_the_file_that_imported_it() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_path(s.main, 1, Private, Root::Crate, &["net"], None),
        );
    });

    let imported = resolve(
        &crates,
        s.viewer_main(),
        PathRoot::Name,
        &["net", "connect"],
        Namespace::Value,
    );
    let not_imported = resolve(
        &crates,
        s.viewer_other(),
        PathRoot::Name,
        &["net", "connect"],
        Namespace::Value,
    );

    assert_eq!(imported.expect("resolves").res, Res::Definition(s.connect));
    assert!(matches!(
        not_imported.expect_err("a bare name is never a package").kind,
        ResolveFaultKind::UnknownName { ref name } if &**name == "net"
    ));
}
