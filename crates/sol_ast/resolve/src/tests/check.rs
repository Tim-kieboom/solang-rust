use ast::Visibility::{Private, Pub};

use super::lab::{
    Lab, Root, crates_of, first_crate, import_glob, import_items, import_path, standard,
};
use super::line;
use crate::{ResolveFaultKind, Resolver};

#[test]
fn a_good_set_of_imports_has_no_faults() {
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
                &[("area", None), ("Point", None)],
            ),
        );
        lab.import(
            s.root,
            s.main,
            import_path(s.main, 2, Private, Root::Crate, &["work", "queue"], None),
        );
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 3, Private, Root::Crate, &["net"]),
        );
    });

    let faults = Resolver::new(&crates).check_imports(s.krate);

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_broken_import_is_reported_although_nothing_uses_it() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_items(
                s.main,
                4,
                Private,
                Root::Crate,
                &["shapes"],
                &[("nothing", None)],
            ),
        );
    });

    let faults = Resolver::new(&crates).check_imports(s.krate);

    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(
        matches!(faults[0].kind, ResolveFaultKind::UnknownItem { ref name } if &**name == "nothing")
    );
    assert_eq!(faults[0].span, line(s.main, 4));
}

#[test]
fn a_private_import_and_a_missing_package_are_reported_each_once() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_items(
                s.main,
                2,
                Private,
                Root::Crate,
                &["shapes"],
                &[("hidden", None)],
            ),
        );
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 5, Private, Root::Crate, &["nowhere"]),
        );
    });

    let faults = Resolver::new(&crates).check_imports(s.krate);

    assert_eq!(faults.len(), 2, "{faults:?}");
    assert!(matches!(
        faults[0].kind,
        ResolveFaultKind::PrivateItem { .. }
    ));
    assert!(matches!(
        faults[1].kind,
        ResolveFaultKind::UnknownPackage { .. }
    ));
}

#[test]
fn an_unknown_crate_is_reported() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_items(
                s.main,
                1,
                Private,
                Root::External("serde"),
                &["json"],
                &[("parse", None)],
            ),
        );
    });

    let faults = Resolver::new(&crates).check_imports(s.krate);

    assert!(matches!(
        faults[0].kind,
        ResolveFaultKind::UnknownCrate { .. }
    ));
}

#[test]
fn each_import_of_a_cycle_is_reported() {
    let mut lab = Lab::new(first_crate(), "app");
    lab.package("src");
    let a = lab.package("src/a");
    let b = lab.package("src/b");
    let a_file = lab.file("src/a/a.sol");
    let b_file = lab.file("src/b/b.sol");
    lab.import(
        a,
        a_file,
        import_items(a_file, 1, Pub, Root::Crate, &["b"], &[("loop", None)]),
    );
    lab.import(
        b,
        b_file,
        import_items(b_file, 1, Pub, Root::Crate, &["a"], &[("loop", None)]),
    );
    let crates = crates_of(vec![lab.finish()]);

    let faults = Resolver::new(&crates).check_imports(first_crate());

    assert_eq!(faults.len(), 2, "{faults:?}");
    assert!(
        faults
            .iter()
            .all(|fault| matches!(fault.kind, ResolveFaultKind::ImportCycle { .. }))
    );
}

#[test]
fn an_unknown_crate_id_has_no_imports_to_check() {
    let (crates, _) = standard(|_, _| {});

    assert!(
        Resolver::new(&crates)
            .check_imports(super::a_third_crate())
            .is_empty()
    );
}
