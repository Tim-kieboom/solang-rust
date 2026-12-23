use ast::Visibility;

use super::{Fixture, NewDefinitionExt, another_crate, definition, viewer};
use crate::{DefKind, Namespace};

#[test]
fn a_type_and_a_value_of_one_name_do_not_clash() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    let krate = fixture.krate;

    let of_type = fixture.define(definition(DefKind::Struct, "Point", package, file));
    let of_value = fixture.define(definition(DefKind::Function, "Point", package, file));
    let (map, faults) = fixture.finish();

    assert!(faults.is_empty(), "{faults:?}");
    let from = viewer(krate, package, file);
    assert_eq!(
        map.lookup(package, Namespace::Type, "Point", &from),
        [of_type]
    );
    assert_eq!(
        map.lookup(package, Namespace::Value, "Point", &from),
        [of_value]
    );
    assert_ne!(
        map.path(of_type).expect("path"),
        map.path(of_value).expect("path")
    );
}

#[test]
fn an_unknown_name_finds_nothing() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    let krate = fixture.krate;
    fixture.define(definition(DefKind::Function, "main", package, file));
    let (map, _) = fixture.finish();

    let from = viewer(krate, package, file);
    assert!(
        map.lookup(package, Namespace::Value, "other", &from)
            .is_empty()
    );
    assert!(
        map.lookup(package, Namespace::Type, "main", &from)
            .is_empty()
    );
}

#[test]
fn an_item_without_a_modifier_is_seen_from_every_file_of_its_package() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let own = fixture.file("src/a.sol");
    let neighbour = fixture.file("src/b.sol");
    let krate = fixture.krate;
    let helper = fixture.define(definition(DefKind::Function, "helper", package, own));
    let (map, _) = fixture.finish();

    assert_eq!(
        map.lookup(
            package,
            Namespace::Value,
            "helper",
            &viewer(krate, package, own)
        ),
        [helper]
    );
    // no modifier is the package: the other file of the folder sees it too (GRAMMAR 2, O132)
    assert_eq!(
        map.lookup(
            package,
            Namespace::Value,
            "helper",
            &viewer(krate, package, neighbour)
        ),
        [helper]
    );
}

#[test]
fn a_pub_this_item_is_seen_from_the_whole_package_but_not_from_another() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let other = fixture.package("src/net");
    let own = fixture.file("src/a.sol");
    let neighbour = fixture.file("src/b.sol");
    let outside = fixture.file("src/net/c.sol");
    let krate = fixture.krate;
    let helper = fixture
        .define(definition(DefKind::Function, "helper", package, own).visible(Visibility::PubThis));
    let (map, _) = fixture.finish();

    for file in [own, neighbour] {
        assert_eq!(
            map.lookup(
                package,
                Namespace::Value,
                "helper",
                &viewer(krate, package, file)
            ),
            [helper]
        );
    }
    assert!(
        map.lookup(
            package,
            Namespace::Value,
            "helper",
            &viewer(krate, other, outside)
        )
        .is_empty()
    );
}

#[test]
fn a_pub_crate_item_is_seen_from_every_package_of_the_crate() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let other = fixture.package("src/net");
    let own = fixture.file("src/a.sol");
    let outside = fixture.file("src/net/c.sol");
    let krate = fixture.krate;
    let shared = fixture.define(
        definition(DefKind::Function, "shared", package, own).visible(Visibility::PubCrate),
    );
    let (map, _) = fixture.finish();

    assert_eq!(
        map.lookup(
            package,
            Namespace::Value,
            "shared",
            &viewer(krate, other, outside)
        ),
        [shared]
    );
}

#[test]
fn only_a_pub_item_is_seen_from_another_crate() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/a.sol");
    let outside = fixture.file("src/b.sol");
    let krate = fixture.krate;
    let public = fixture
        .define(definition(DefKind::Function, "public", package, file).visible(Visibility::Pub));
    fixture.define(
        definition(DefKind::Function, "internal", package, file).visible(Visibility::PubCrate),
    );
    let (map, _) = fixture.finish();

    let other_crate = another_crate();
    assert_ne!(other_crate, krate);
    let from_other = viewer(other_crate, package, outside);
    assert_eq!(
        map.lookup(package, Namespace::Value, "public", &from_other),
        [public]
    );
    assert!(
        map.lookup(package, Namespace::Value, "internal", &from_other)
            .is_empty()
    );
}

#[test]
fn named_ignores_visibility_and_names_in_is_sorted() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/a.sol");
    let id = fixture.define(definition(DefKind::Function, "zeta", package, file));
    fixture.define(definition(DefKind::Function, "alpha", package, file));
    fixture.define(definition(DefKind::Function, "mid", package, file));
    let (map, _) = fixture.finish();

    assert_eq!(map.named(package, Namespace::Value, "zeta"), [id]);
    let names: Vec<String> = map
        .names_in(package, Namespace::Value)
        .iter()
        .map(|name| name.to_string())
        .collect();
    assert_eq!(names, ["alpha", "mid", "zeta"]);
}

#[test]
fn the_same_name_in_two_packages_is_two_items() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let net = fixture.package("src/net");
    let root_file = fixture.file("src/a.sol");
    let net_file = fixture.file("src/net/a.sol");
    let krate = fixture.krate;
    let first = fixture
        .define(definition(DefKind::Struct, "Client", root, root_file).visible(Visibility::Pub));
    let second = fixture
        .define(definition(DefKind::Struct, "Client", net, net_file).visible(Visibility::Pub));
    let (map, faults) = fixture.finish();

    assert!(faults.is_empty());
    assert_eq!(
        map.lookup(
            root,
            Namespace::Type,
            "Client",
            &viewer(krate, root, root_file)
        ),
        [first]
    );
    assert_eq!(
        map.lookup(
            net,
            Namespace::Type,
            "Client",
            &viewer(krate, net, net_file)
        ),
        [second]
    );
}
