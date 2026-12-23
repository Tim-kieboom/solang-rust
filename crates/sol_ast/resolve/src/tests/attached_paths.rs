//! Paths that end in an attached member (`Point.length` where `length` is written in another package than
//! `Point`): the [`Attached`] of the crate is what lets the resolver see them.

use ast::{
    TypeNode, Visibility,
    Visibility::{Private, Pub},
};
use collect::{DefId, DefKind, Namespace};
use utils::collections::shared_str::SharedStr;

use super::lab::{Root, Standard, import_items, standard_with};
use super::raw_path;
use crate::{Attached, Crates, PathRoot, Res, ResolveFaultKind, Resolver};

fn custom(name: &str) -> TypeNode {
    TypeNode::Custom(SharedStr::new(name))
}

/// `Point` and `Shape` imported by `main.sol` and `other.sol`, and a method `name` of `receiver` written in
/// `other.sol`.
fn with_method(
    receiver: &str,
    name: &str,
    visibility: Visibility,
) -> (Crates, Standard, DefId, Attached) {
    let (crates, s, method) = standard_with(vec![], |lab, s| {
        for file in [s.main, s.other] {
            lab.import(
                s.root,
                file,
                import_items(
                    file,
                    1,
                    Private,
                    Root::Crate,
                    &["shapes"],
                    &[("Point", None), ("Shape", None)],
                ),
            );
        }
        lab.unattached(
            custom(receiver),
            receiver,
            DefKind::Method,
            name,
            s.root,
            s.other,
            visibility,
        )
    });

    let mut faults: Vec<crate::ResolveFault> = vec![];
    let attached = Resolver::new(&crates).attach_members(s.krate, &mut faults);
    assert!(faults.is_empty(), "{faults:?}");
    (crates, s, method, attached)
}

fn resolve(
    crates: &Crates,
    attached: &Attached,
    from: collect::Viewer,
    root: PathRoot,
    names: &[&str],
) -> Result<crate::ResolvedPath, crate::ResolveFault> {
    let path = raw_path(from.file, root, names);
    Resolver::new(crates)
        .with_attached(attached)
        .resolve_path(&from, &path, Namespace::Value)
}

fn tail(path: &crate::ResolvedPath) -> Vec<String> {
    path.tail
        .iter()
        .map(|segment| segment.name.to_string())
        .collect()
}

#[test]
fn an_attached_method_is_a_member_of_its_type() {
    let (crates, s, method, attached) = with_method("Point", "length", Pub);

    let resolved = resolve(
        &crates,
        &attached,
        s.viewer_main(),
        PathRoot::Name,
        &["Point", "length"],
    )
    .expect("resolves");

    assert_eq!(resolved.res, Res::Definition(method));
    assert!(resolved.tail.is_empty());
}

#[test]
fn an_attached_method_is_found_from_a_full_path_too() {
    let (crates, s, method, attached) = with_method("Point", "length", Pub);

    let resolved = resolve(
        &crates,
        &attached,
        s.viewer_main(),
        PathRoot::Crate,
        &["shapes", "Point", "length"],
    )
    .expect("resolves");

    assert_eq!(resolved.res, Res::Definition(method));
}

#[test]
fn without_the_attached_members_the_method_stays_in_the_tail() {
    let (crates, s, _method, _attached) = with_method("Point", "length", Pub);
    let path = raw_path(s.main, PathRoot::Name, &["Point", "length"]);

    let resolved = Resolver::new(&crates)
        .resolve_path(&s.viewer_main(), &path, Namespace::Value)
        .expect("resolves");

    assert_eq!(resolved.res, Res::Definition(s.point_type));
    assert_eq!(tail(&resolved), ["length"]);
}

#[test]
fn a_method_of_another_type_is_not_a_member() {
    let (crates, s, _method, attached) = with_method("Shape", "length", Pub);

    let resolved = resolve(
        &crates,
        &attached,
        s.viewer_main(),
        PathRoot::Name,
        &["Point", "length"],
    )
    .expect("resolves");

    assert_eq!(resolved.res, Res::Definition(s.point_type));
    assert_eq!(tail(&resolved), ["length"]);
}

#[test]
fn an_attached_method_without_a_modifier_is_visible_in_its_package_and_not_in_another() {
    let (crates, s, method, attached) = with_method("Point", "length", Private);

    // written in `other.sol`, seen from the whole package (`main.sol` too), not from another package
    let inside = resolve(
        &crates,
        &attached,
        s.viewer_main(),
        PathRoot::Name,
        &["Point", "length"],
    )
    .expect("resolves");
    let outside = resolve(
        &crates,
        &attached,
        s.viewer_a(),
        PathRoot::Name,
        &["Point", "length"],
    )
    .expect_err("private");

    assert_eq!(inside.res, Res::Definition(method));
    assert!(matches!(outside.kind, ResolveFaultKind::PrivateItem { .. }));
}

#[test]
fn a_variant_wins_over_an_attached_method_of_the_same_name() {
    let (crates, s, method, attached) = with_method("Shape", "Circle", Pub);

    let resolved = resolve(
        &crates,
        &attached,
        s.viewer_main(),
        PathRoot::Name,
        &["Shape", "Circle"],
    )
    .expect("resolves");

    assert_eq!(resolved.res, Res::Definition(s.circle));
    assert_ne!(resolved.res, Res::Definition(method));
}

#[test]
fn what_follows_an_attached_method_is_the_tail() {
    let (crates, s, method, attached) = with_method("Point", "length", Pub);

    let resolved = resolve(
        &crates,
        &attached,
        s.viewer_main(),
        PathRoot::Name,
        &["Point", "length", "more"],
    )
    .expect("resolves");

    assert_eq!(resolved.res, Res::Definition(method));
    assert_eq!(tail(&resolved), ["more"]);
}
