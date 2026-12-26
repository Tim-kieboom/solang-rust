use ast::Visibility::{Private, Pub};
use collect::DefKind;

use super::lab::{Root, import_glob, import_items, look_up, standard, standard_with};
use crate::{Res, ResolveFaultKind, ResolveFaultTag, Slot};

fn definition(id: collect::DefId) -> Option<Res> {
    Some(Res::Definition(id))
}

#[test]
fn a_glob_brings_in_the_items_the_file_can_see() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 1, Private, Root::Crate, &["shapes"]),
        );
    });

    let visible = look_up(&crates, &s.viewer_main(), Slot::Value, "area");
    let private = look_up(&crates, &s.viewer_main(), Slot::Value, "hidden");

    assert_eq!(visible.expect("resolves"), definition(s.area));
    assert_eq!(private.expect("resolves"), None);
}

#[test]
fn a_glob_does_not_bring_in_child_packages() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 1, Private, Root::Crate, &[]),
        );
    });

    let package = look_up(&crates, &s.viewer_main(), Slot::Package, "net");

    assert_eq!(package.expect("resolves"), None);
}

#[test]
fn a_glob_names_a_package_that_exists() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 3, Private, Root::Crate, &["nowhere"]),
        );
    });

    // a name is not lost to the broken glob; the glob itself is reported by `check_imports`
    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "anything");
    let faults = crate::Resolver::new(&crates).check_imports(s.krate);

    assert_eq!(found.expect("no fault"), None);
    assert!(
        matches!(&faults[0].kind, ResolveFaultKind::UnknownPackage { name } if &**name == "nowhere")
    );
}

#[test]
fn an_explicit_import_wins_over_a_glob() {
    // `connect` of the glob (`net`) and another `connect` of an explicit import (`shapes`)
    let (crates, s, own) = standard_with(vec![], |lab, s| {
        let own = lab.define(DefKind::Function, "connect", s.shapes, s.b, Pub);
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 1, Private, Root::Crate, &["net"]),
        );
        lab.import(
            s.root,
            s.main,
            import_items(
                s.main,
                2,
                Private,
                Root::Crate,
                &["shapes"],
                &[("connect", None)],
            ),
        );
        own
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "connect");

    assert_eq!(found.expect("resolves"), definition(own));
    assert_ne!(definition(own), definition(s.connect));
}

#[test]
fn two_globs_with_different_items_of_one_name_are_ambiguous_where_it_is_used() {
    let (crates, s, _) = standard_with(vec![], |lab, s| {
        lab.define(DefKind::Function, "connect", s.shapes, s.b, Pub);
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 1, Private, Root::Crate, &["net"]),
        );
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 2, Private, Root::Crate, &["shapes"]),
        );
    });

    let used = look_up(&crates, &s.viewer_main(), Slot::Value, "connect").expect_err("ambiguous");
    let unrelated = look_up(&crates, &s.viewer_main(), Slot::Value, "area");

    assert!(
        matches!(used.kind, ResolveFaultKind::AmbiguousName { ref name } if &**name == "connect")
    );
    assert_eq!(unrelated.expect("only one glob has it"), definition(s.area));
}

#[test]
fn the_same_item_through_two_globs_is_not_ambiguous() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 1, Private, Root::Crate, &["shapes"]),
        );
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 2, Private, Root::Crate, &["shapes"]),
        );
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "area");

    assert_eq!(found.expect("resolves"), definition(s.area));
}

// ---- re-exported globs (review R1, R2) ----

/// A package `hub` whose `pub import`s are `exports`, imported by name into `main`: `import .hub.{connect}`.
/// `net` and `shapes` each define a `connect`; the result is what `connect` means to `main`.
fn through_hub(
    exports: impl FnOnce(
        &mut super::lab::Lab,
        &super::lab::Standard,
        collect::PackageIndex,
        utils::span::FileId,
    ),
) -> (crate::Crates, super::lab::Standard, collect::DefId) {
    let (crates, s, own) = standard_with(vec![], |lab, s| {
        let own = lab.define(DefKind::Function, "connect", s.shapes, s.b, Pub);
        let hub = lab.package("src/hub");
        let file = lab.file("src/hub/h.sol");
        exports(lab, s, hub, file);
        lab.import(
            s.root,
            s.main,
            import_items(
                s.main,
                1,
                Private,
                Root::Crate,
                &["hub"],
                &[("connect", None)],
            ),
        );
        own
    });
    (crates, s, own)
}

#[test]
fn a_re_exported_explicit_name_wins_over_a_re_exported_glob_written_before_it() {
    let (crates, s, own) = through_hub(|lab, s, hub, file| {
        lab.import(hub, file, import_glob(file, 1, Pub, Root::Crate, &["net"]));
        lab.import(
            hub,
            file,
            import_items(file, 2, Pub, Root::Crate, &["shapes"], &[("connect", None)]),
        );
        let _ = s;
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "connect");

    assert_eq!(found.expect("resolves"), definition(own));
    assert_ne!(definition(own), definition(s.connect));
}

#[test]
fn two_re_exported_globs_with_different_items_of_one_name_are_ambiguous() {
    let (crates, s, _) = through_hub(|lab, _, hub, file| {
        lab.import(hub, file, import_glob(file, 1, Pub, Root::Crate, &["net"]));
        lab.import(
            hub,
            file,
            import_glob(file, 2, Pub, Root::Crate, &["shapes"]),
        );
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "connect");

    assert_eq!(
        found.expect_err("ambiguous").kind.tag(),
        ResolveFaultTag::AmbiguousName
    );
}

#[test]
fn the_same_item_through_two_re_exported_globs_is_not_ambiguous() {
    let (crates, s, _) = through_hub(|lab, _, hub, file| {
        lab.import(hub, file, import_glob(file, 1, Pub, Root::Crate, &["net"]));
        lab.import(hub, file, import_glob(file, 2, Pub, Root::Crate, &["net"]));
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "connect");

    assert_eq!(found.expect("resolves"), definition(s.connect));
}

// ---- cycles ----

/// Packages `a` and `b` that re-export from each other.
fn cycle_project(
    a_imports: impl FnOnce(&mut super::lab::Lab, collect::PackageIndex, utils::span::FileId),
    b_imports: impl FnOnce(&mut super::lab::Lab, collect::PackageIndex, utils::span::FileId),
) -> (
    crate::Crates,
    collect::Viewer,
    collect::DefId,
    collect::DefId,
) {
    use super::lab::{Lab, crates_of, first_crate};

    let mut lab = Lab::new(first_crate(), "app");
    let root = lab.package("src");
    let a = lab.package("src/a");
    let b = lab.package("src/b");
    let main = lab.file("src/main.sol");
    let a_file = lab.file("src/a/a.sol");
    let b_file = lab.file("src/b/b.sol");
    let viewer_a = lab.define(DefKind::Function, "fromA", a, a_file, Pub);
    let from_b = lab.define(DefKind::Function, "fromB", b, b_file, Pub);
    a_imports(&mut lab, a, a_file);
    b_imports(&mut lab, b, b_file);
    lab.import(
        root,
        main,
        import_glob(main, 1, Private, Root::Crate, &["a"]),
    );
    let viewer = lab.viewer(root, main);
    (crates_of(vec![lab.finish()]), viewer, viewer_a, from_b)
}

#[test]
fn a_name_that_no_glob_re_exports_is_not_searched_along_every_path() {
    use super::lab::{Lab, crates_of, first_crate};
    const PACKAGES: usize = 8;

    // every package globs every other one: without memoisation a missing name visits every simple path
    let mut lab = Lab::new(first_crate(), "app");
    let root = lab.package("src");
    let main = lab.file("src/main.sol");
    let packages: Vec<_> = (0..PACKAGES)
        .map(|index| {
            let package = lab.package(&format!("src/p{index}"));
            (index, package, lab.file(&format!("src/p{index}/f.sol")))
        })
        .collect();
    for &(index, package, file) in &packages {
        for &(other, _, _) in packages.iter().filter(|(other, ..)| *other != index) {
            let path = format!("p{other}");
            lab.import(
                package,
                file,
                import_glob(file, other, Pub, Root::Crate, &[&path]),
            );
        }
    }
    lab.import(
        root,
        main,
        import_glob(main, 1, Private, Root::Crate, &["p0"]),
    );
    let viewer = lab.viewer(root, main);
    let crates = crates_of(vec![lab.finish()]);

    let mut lookup = crate::scope::Lookup::new(&crates);
    let found = lookup.scope(
        &viewer,
        Slot::Value,
        &utils::collections::shared_str::SharedStr::new("nothing"),
        super::line(viewer.file, 99),
    );

    assert_eq!(found.expect("resolves"), None);
    assert!(
        lookup.visits() <= PACKAGES * PACKAGES,
        "{} package visits",
        lookup.visits()
    );
}

#[test]
fn mutual_glob_re_exports_are_legal() {
    let (crates, from, viewer_a, from_b) = cycle_project(
        |lab, package, file| {
            lab.import(
                package,
                file,
                import_glob(file, 1, Pub, Root::Crate, &["b"]),
            )
        },
        |lab, package, file| {
            lab.import(
                package,
                file,
                import_glob(file, 1, Pub, Root::Crate, &["a"]),
            )
        },
    );

    let through_a = look_up(&crates, &from, Slot::Value, "fromA");
    let through_b = look_up(&crates, &from, Slot::Value, "fromB");
    let nowhere = look_up(&crates, &from, Slot::Value, "missing");

    assert_eq!(through_a.expect("resolves"), definition(viewer_a));
    assert_eq!(through_b.expect("resolves"), definition(from_b));
    assert_eq!(nowhere.expect("a miss is no fault"), None);
}

#[test]
fn explicit_re_exports_that_chase_each_other_are_an_import_cycle() {
    let (crates, from, _, _) = cycle_project(
        |lab, package, file| {
            let import = import_items(file, 1, Pub, Root::Crate, &["b"], &[("loop", None)]);
            lab.import(package, file, import);
        },
        |lab, package, file| {
            let import = import_items(file, 1, Pub, Root::Crate, &["a"], &[("loop", None)]);
            lab.import(package, file, import);
        },
    );

    let fault = look_up(&crates, &from, Slot::Value, "loop").expect_err("a cycle");

    assert!(matches!(fault.kind, ResolveFaultKind::ImportCycle { ref name } if &**name == "loop"));
}

#[test]
fn an_explicit_re_export_through_a_glob_that_never_reaches_a_declaration_is_an_import_cycle() {
    let (crates, from, _, _) = cycle_project(
        |lab, package, file| {
            let import = import_items(file, 1, Pub, Root::Crate, &["b"], &[("y", None)]);
            lab.import(package, file, import);
        },
        |lab, package, file| {
            lab.import(
                package,
                file,
                import_glob(file, 1, Pub, Root::Crate, &["a"]),
            )
        },
    );

    let fault = look_up(&crates, &from, Slot::Value, "y").expect_err("a cycle");

    assert!(fault.kind.tag() == ResolveFaultTag::ImportCycle);
}

#[test]
fn a_re_export_chain_that_reaches_a_declaration_is_no_cycle() {
    let (crates, from, viewer_a, _) = cycle_project(
        |lab, package, file| {
            let import = import_items(
                file,
                1,
                Pub,
                Root::Crate,
                &["b"],
                &[("fromB", Some("viaB"))],
            );
            lab.import(package, file, import);
        },
        |lab, package, file| {
            lab.import(
                package,
                file,
                import_glob(file, 1, Pub, Root::Crate, &["a"]),
            )
        },
    );

    let own = look_up(&crates, &from, Slot::Value, "fromA");
    let chained = look_up(&crates, &from, Slot::Value, "viaB");

    assert_eq!(own.expect("resolves"), definition(viewer_a));
    assert!(matches!(
        chained.expect("resolves"),
        Some(Res::Definition(_))
    ));
}

// ---- a broken glob (review, resolve Minor) ----

#[test]
fn a_glob_of_a_package_that_does_not_exist_does_not_break_the_other_names() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 1, Private, Root::Crate, &["nowhere"]),
        );
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 2, Private, Root::Crate, &["shapes"]),
        );
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "area");
    let faults = crate::Resolver::new(&crates).check_imports(s.krate);

    assert_eq!(found.expect("resolves"), definition(s.area));
    // the broken glob is still reported, once, where it is written
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert_eq!(faults[0].kind.tag(), ResolveFaultTag::UnknownPackage);
}

#[test]
fn a_broken_pub_import_the_viewer_cannot_see_does_not_leak_its_fault() {
    use ast::Visibility::PubThis;

    let (crates, s, _) = through_hub(|lab, _, hub, file| {
        // only the package `hub` may use this re-export, and it points nowhere
        lab.import(
            hub,
            file,
            import_items(
                file,
                1,
                PubThis,
                Root::Crate,
                &["nowhere"],
                &[("connect", None)],
            ),
        );
    });

    let found = look_up(&crates, &s.viewer_main(), Slot::Value, "connect");

    assert_eq!(
        found.expect_err("private").kind.tag(),
        ResolveFaultTag::PrivateItem
    );
}
