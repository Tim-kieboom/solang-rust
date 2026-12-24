use ast::Visibility::Private;

use super::lab::{Root, import_glob, import_items, import_path, standard};
use crate::{
    BindingResolution, ImportResolution, Res, ResolveFaultKind, ResolvedImport, Resolver, Slot,
};

fn binding<'a>(resolution: &'a ImportResolution, name: &str) -> &'a BindingResolution {
    let ResolvedImport::Bindings(bindings) = &resolution.resolved else {
        panic!("not an import of names: {resolution:?}");
    };
    bindings
        .iter()
        .find(|binding| &*binding.name == name)
        .unwrap_or_else(|| panic!("no binding {name} in {bindings:?}"))
}

fn outcome(binding: &BindingResolution, slot: Slot) -> &Result<Option<Res>, crate::ResolveFault> {
    &binding
        .slots
        .iter()
        .find(|resolution| resolution.slot == slot)
        .unwrap_or_else(|| panic!("no slot {slot:?}"))
        .outcome
}

#[test]
fn an_import_without_names_has_no_resolution() {
    let (crates, s) = standard(|_, _| {});

    assert!(
        Resolver::new(&crates)
            .import_resolutions(s.krate)
            .is_empty()
    );
}

#[test]
fn a_resolution_points_at_its_import_record() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_path(s.main, 1, Private, Root::Crate, &["net"], None),
        );
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 2, Private, Root::Crate, &["shapes"]),
        );
    });

    let resolutions = Resolver::new(&crates).import_resolutions(s.krate);

    let map = crates.get(s.krate).expect("crate");
    let files: Vec<_> = resolutions
        .iter()
        .map(|resolution| resolution.record.record(map).import().span)
        .collect();
    assert_eq!(
        files,
        map.imports()
            .iter()
            .map(|r| r.import().span)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_name_is_resolved_in_every_slot() {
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

    let resolutions = Resolver::new(&crates).import_resolutions(s.krate);
    let point = binding(&resolutions[0], "Point");

    assert_eq!(
        outcome(point, Slot::Type).as_ref().expect("no fault"),
        &Some(Res::Definition(s.point_type))
    );
    assert_eq!(
        outcome(point, Slot::Value).as_ref().expect("no fault"),
        &Some(Res::Definition(s.point_function))
    );
    assert_eq!(
        outcome(point, Slot::Package).as_ref().expect("no fault"),
        &None
    );
}

#[test]
fn the_binding_has_the_name_it_is_used_by() {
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
                &[("area", Some("size"))],
            ),
        );
    });

    let resolutions = Resolver::new(&crates).import_resolutions(s.krate);

    let size = binding(&resolutions[0], "size");
    assert_eq!(
        outcome(size, Slot::Value).as_ref().expect("no fault"),
        &Some(Res::Definition(s.area))
    );
}

#[test]
fn a_package_import_resolves_in_the_package_slot() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_path(s.main, 1, Private, Root::Crate, &["net"], None),
        );
    });

    let resolutions = Resolver::new(&crates).import_resolutions(s.krate);

    let net = binding(&resolutions[0], "net");
    assert_eq!(
        outcome(net, Slot::Package).as_ref().expect("no fault"),
        &Some(Res::Package {
            krate: s.krate,
            package: s.net
        })
    );
}

#[test]
fn a_glob_resolves_to_the_package_it_brings_in() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 1, Private, Root::Crate, &["shapes"]),
        );
    });

    let resolutions = Resolver::new(&crates).import_resolutions(s.krate);

    let ResolvedImport::Glob(package) = &resolutions[0].resolved else {
        panic!("not a glob: {:?}", resolutions[0]);
    };
    assert_eq!(
        package.as_ref().expect("no fault"),
        &Res::Package {
            krate: s.krate,
            package: s.shapes
        }
    );
}

#[test]
fn an_unknown_name_is_a_fault_in_its_slots() {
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
                &[("nothing", None)],
            ),
        );
    });

    let resolutions = Resolver::new(&crates).import_resolutions(s.krate);

    let nothing = binding(&resolutions[0], "nothing");
    let fault = outcome(nothing, Slot::Type).as_ref().expect_err("a fault");
    assert!(matches!(
        &fault.kind,
        ResolveFaultKind::UnknownItem { name } if &**name == "nothing"
    ));
}

#[test]
fn a_glob_of_an_unknown_package_is_a_fault() {
    let (crates, s) = standard(|lab, s| {
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 1, Private, Root::Crate, &["nowhere"]),
        );
    });

    let resolutions = Resolver::new(&crates).import_resolutions(s.krate);

    let ResolvedImport::Glob(package) = &resolutions[0].resolved else {
        panic!("not a glob");
    };
    assert!(package.is_err());
}

#[test]
fn the_faults_of_the_resolutions_are_the_faults_of_check_imports() {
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
                &[("nothing", None)],
            ),
        );
        lab.import(
            s.root,
            s.main,
            import_glob(s.main, 2, Private, Root::Crate, &["nowhere"]),
        );
        lab.import(
            s.root,
            s.main,
            import_path(s.main, 3, Private, Root::Crate, &["net"], None),
        );
    });
    let resolver = Resolver::new(&crates);

    let from_resolutions = resolver
        .import_resolutions(s.krate)
        .iter()
        .map(|resolution| resolution.faults().len())
        .sum::<usize>();

    assert_eq!(from_resolutions, 2);
    assert_eq!(resolver.check_imports(s.krate).len(), 2);
}
