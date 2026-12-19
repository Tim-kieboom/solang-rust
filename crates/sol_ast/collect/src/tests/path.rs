use utils::collections::shared_str::SharedStr;

use crate::{DefKind, DefPath, SegmentKind};

fn name(text: &str) -> SharedStr {
    SharedStr::new(text)
}

#[test]
fn a_path_starts_with_the_crate() {
    assert_eq!(DefPath::new(name("app")).to_string(), "app");
}

#[test]
fn packages_and_items_are_separated_by_dots() {
    let path = DefPath::new(name("app"))
        .child(SegmentKind::Package, name("net"))
        .child(SegmentKind::Type, name("Client"));
    assert_eq!(path.to_string(), "app.net.Client");
}

#[test]
fn members_are_separated_by_double_colons() {
    let path = DefPath::new(name("app"))
        .child(SegmentKind::Type, name("Client"))
        .child(SegmentKind::Member(DefKind::Method), name("connect"));
    assert_eq!(path.to_string(), "app.Client::connect");
}

#[test]
fn an_impl_block_shows_its_number() {
    let path = DefPath::new(name("app"))
        .child(SegmentKind::Type, name("Client"))
        .child(SegmentKind::Impl, name(""))
        .with_last_disambiguator(2);
    assert_eq!(path.to_string(), "app.Client::{impl#2}");
}

#[test]
fn a_second_definition_of_a_name_shows_its_number() {
    let first = DefPath::new(name("app")).child(SegmentKind::Value, name("helper"));
    let second = first.clone().with_last_disambiguator(1);
    assert_eq!(first.to_string(), "app.helper");
    assert_eq!(second.to_string(), "app.helper#1");
}

#[test]
fn the_type_and_the_value_of_one_name_are_different_paths() {
    let of_type = DefPath::new(name("app")).child(SegmentKind::Type, name("Point"));
    let of_value = DefPath::new(name("app")).child(SegmentKind::Value, name("Point"));
    assert_ne!(of_type, of_value);
    assert_eq!(of_type.to_string(), of_value.to_string());
}
