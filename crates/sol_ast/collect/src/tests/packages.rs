use ast::Visibility;

use super::{Fixture, NewDefinitionExt, another_crate, definition, viewer};
use crate::{DefKind, Namespace};

#[test]
fn the_root_package_is_the_one_without_names() {
    let mut fixture = Fixture::new();
    fixture.package("src/net");
    let root = fixture.package("src");
    let (map, _) = fixture.finish();

    assert_eq!(map.root_package(), Some(root));
}

#[test]
fn a_crate_without_a_src_folder_has_no_root_package() {
    let mut fixture = Fixture::new();
    fixture.package("tests");
    let (map, _) = fixture.finish();

    assert_eq!(map.root_package(), None);
}

#[test]
fn a_child_package_is_found_by_the_name_of_its_folder() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let net = fixture.package("src/net");
    let (map, _) = fixture.finish();

    assert_eq!(map.child_package(root, "net"), Some(net));
    assert_eq!(map.child_package(root, "missing"), None);
}

#[test]
fn a_grandchild_is_not_a_child() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let net = fixture.package("src/net");
    let tcp = fixture.package("src/net/tcp");
    let (map, _) = fixture.finish();

    assert_eq!(map.child_package(root, "tcp"), None);
    assert_eq!(map.child_package(net, "tcp"), Some(tcp));
}

#[test]
fn a_child_of_a_child_needs_a_package_in_between() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net/tcp");
    let (map, _) = fixture.finish();

    assert_eq!(map.child_package(root, "net"), None);
}

#[test]
fn the_tests_folder_is_a_child_of_the_root_package() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let tests = fixture.package("tests");
    let (map, _) = fixture.finish();

    assert_eq!(map.child_package(root, "tests"), Some(tests));
}

#[test]
fn child_packages_are_listed_in_the_order_they_were_made() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let zebra = fixture.package("src/zebra");
    fixture.package("src/zebra/stripes");
    let apple = fixture.package("src/apple");
    let (map, _) = fixture.finish();

    assert_eq!(map.child_packages(root).collect::<Vec<_>>(), [zebra, apple]);
}

#[test]
fn a_package_without_children_lists_none() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let (map, _) = fixture.finish();

    assert_eq!(map.child_packages(root).count(), 0);
}

#[test]
fn a_package_is_found_by_its_names() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let tcp = fixture.package("src/net/tcp");
    fixture.package("src/net");
    let (map, _) = fixture.finish();

    assert_eq!(map.package_by_names(&[]), Some(root));
    assert_eq!(map.package_by_names(&["net", "tcp"]), Some(tcp));
    assert_eq!(map.package_by_names(&["tcp"]), None);
}

#[test]
fn a_private_item_of_another_crate_is_not_seen_even_when_the_indexes_match() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    fixture.define(definition(DefKind::Function, "helper", package, file));
    let (map, _) = fixture.finish();

    let outsider = viewer(another_crate(), package, file);
    assert!(
        map.lookup(package, Namespace::Value, "helper", &outsider)
            .is_empty()
    );
}

#[test]
fn a_pub_this_item_of_another_crate_is_not_seen_even_when_the_package_index_matches() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    fixture.define(
        definition(DefKind::Function, "helper", package, file).visible(Visibility::PubThis),
    );
    let (map, _) = fixture.finish();

    let outsider = viewer(another_crate(), package, file);
    assert!(
        map.lookup(package, Namespace::Value, "helper", &outsider)
            .is_empty()
    );
}
