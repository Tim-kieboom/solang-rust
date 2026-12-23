use ast::Visibility;
use utils::fault::Faultable;

use super::{Fixture, NewDefinitionExt, definition, line};
use crate::{CollectFaultKind, DefKind, Namespace};

#[test]
fn a_name_defined_twice_in_one_file_is_a_fault_at_the_later_one() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    fixture.define(definition(DefKind::Function, "helper", package, file).at(3));
    fixture.define(definition(DefKind::Function, "helper", package, file).at(9));
    let (_, faults) = fixture.finish();

    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].span, line(file, 9));
    let CollectFaultKind::DuplicateItem {
        name,
        namespace,
        first,
    } = faults[0].kind()
    else {
        panic!("a duplicate: {:?}", faults[0].kind());
    };
    assert_eq!(&**name, "helper");
    assert_eq!(*namespace, Some(Namespace::Value));
    assert_eq!(*first, line(file, 3));
}

#[test]
fn the_message_names_the_item_and_the_namespace() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    fixture.define(definition(DefKind::Struct, "Point", package, file));
    fixture.define(definition(DefKind::Enum, "Point", package, file));
    let (_, faults) = fixture.finish();

    let message = faults[0].kind().to_string();
    assert!(message.contains("type `Point`"), "{message}");
    assert!(message.contains("defined twice"), "{message}");
}

#[test]
fn two_items_without_a_modifier_in_different_files_clash() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let first = fixture.file("src/a.sol");
    let second = fixture.file("src/b.sol");
    fixture.define(definition(DefKind::Function, "helper", package, first));
    fixture.define(definition(DefKind::Function, "helper", package, second));
    let (_, faults) = fixture.finish();

    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(matches!(
        &faults[0].kind,
        CollectFaultKind::DuplicateItem { name, .. } if &**name == "helper"
    ));
}

#[test]
fn a_private_item_clashes_with_a_package_item_of_another_file() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let private_file = fixture.file("src/a.sol");
    let shared_file = fixture.file("src/c.sol");
    fixture.define(definition(
        DefKind::Function,
        "helper",
        package,
        private_file,
    ));
    fixture.define(
        definition(DefKind::Function, "helper", package, shared_file)
            .visible(Visibility::PubThis)
            .at(5),
    );
    let (_, faults) = fixture.finish();

    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].span, line(shared_file, 5));
}

#[test]
fn the_order_of_the_two_definitions_does_not_decide_whether_they_clash() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let shared_file = fixture.file("src/a.sol");
    let private_file = fixture.file("src/b.sol");
    fixture.define(
        definition(DefKind::Function, "helper", package, shared_file).visible(Visibility::PubThis),
    );
    fixture.define(definition(
        DefKind::Function,
        "helper",
        package,
        private_file,
    ));
    let (_, faults) = fixture.finish();

    assert_eq!(faults.len(), 1);
}

#[test]
fn two_package_items_clash_whatever_their_files() {
    for visibility in [Visibility::PubThis, Visibility::PubCrate, Visibility::Pub] {
        let mut fixture = Fixture::new();
        let package = fixture.package("src");
        let first = fixture.file("src/a.sol");
        let second = fixture.file("src/b.sol");
        fixture.define(definition(DefKind::Struct, "Point", package, first).visible(visibility));
        fixture.define(definition(DefKind::Struct, "Point", package, second).visible(visibility));
        let (_, faults) = fixture.finish();

        assert_eq!(faults.len(), 1, "{visibility:?}");
    }
}

#[test]
fn a_type_and_a_value_of_one_name_are_no_duplicate() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    fixture.define(definition(DefKind::Struct, "Point", package, file));
    fixture.define(definition(DefKind::Function, "Point", package, file));
    let (_, faults) = fixture.finish();

    assert!(faults.is_empty());
}

#[test]
fn different_kinds_in_one_namespace_clash() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    fixture.define(definition(DefKind::Struct, "Shape", package, file));
    fixture.define(definition(DefKind::TypeAlias, "Shape", package, file));
    fixture.define(definition(DefKind::Function, "run", package, file));
    fixture.define(definition(DefKind::Constant, "run", package, file));
    let (_, faults) = fixture.finish();

    assert_eq!(faults.len(), 2);
}

#[test]
fn the_same_name_in_two_packages_is_no_duplicate() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let net = fixture.package("src/net");
    let root_file = fixture.file("src/a.sol");
    let net_file = fixture.file("src/net/a.sol");
    fixture.define(definition(DefKind::Struct, "Client", root, root_file).visible(Visibility::Pub));
    fixture.define(definition(DefKind::Struct, "Client", net, net_file).visible(Visibility::Pub));
    let (_, faults) = fixture.finish();

    assert!(faults.is_empty());
}

#[test]
fn every_later_definition_that_clashes_is_reported() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    for number in [1, 4, 8] {
        fixture.define(definition(DefKind::Function, "run", package, file).at(number));
    }
    let (_, faults) = fixture.finish();

    let lines: Vec<usize> = faults.iter().map(|fault| fault.span.start.line).collect();
    assert_eq!(lines, [4, 8]);
}

#[test]
fn faults_come_in_source_order_whatever_the_order_of_the_names() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    fixture.define(definition(DefKind::Function, "zeta", package, file).at(1));
    fixture.define(definition(DefKind::Function, "alpha", package, file).at(2));
    fixture.define(definition(DefKind::Function, "zeta", package, file).at(3));
    fixture.define(definition(DefKind::Function, "alpha", package, file).at(4));
    let (_, faults) = fixture.finish();

    let lines: Vec<usize> = faults.iter().map(|fault| fault.span.start.line).collect();
    assert_eq!(lines, [3, 4]);
}

#[test]
fn a_duplicate_is_reported_even_when_nothing_uses_the_name() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    fixture.define(definition(DefKind::Constant, "UNUSED", package, file));
    fixture.define(definition(DefKind::Constant, "UNUSED", package, file));
    let (map, faults) = fixture.finish();

    assert_eq!(faults.len(), 1);
    assert_eq!(map.named(package, Namespace::Value, "UNUSED").len(), 2);
}

#[test]
fn the_two_definitions_of_a_name_keep_their_own_paths() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    let first = fixture.define(definition(DefKind::Function, "run", package, file));
    let second = fixture.define(definition(DefKind::Function, "run", package, file));
    let (map, _) = fixture.finish();

    assert_eq!(map.path(first).expect("path").to_string(), "app.run");
    assert_eq!(map.path(second).expect("path").to_string(), "app.run#1");
}

#[test]
fn members_with_one_name_are_no_item_duplicate() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    let point = fixture.define(definition(DefKind::Struct, "Point", package, file));
    fixture
        .builder
        .define_member(point, definition(DefKind::Field, "x", package, file));
    fixture
        .builder
        .define_member(point, definition(DefKind::Method, "x", package, file));
    let (_, faults) = fixture.finish();

    assert!(faults.is_empty());
}
