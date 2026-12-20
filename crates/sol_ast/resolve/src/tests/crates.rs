use ast::GlobalContext;
use collect::DefMapBuilder;
use utils::collections::shared_str::SharedStr;

use super::{World, a_third_crate, another_crate};
use crate::{AddCrateError, Crates};

fn empty_map(krate: ast::CrateId, name: &str) -> collect::DefMap {
    DefMapBuilder::new(krate, SharedStr::new(name)).finish().0
}

#[test]
fn a_crate_is_found_by_its_name_and_by_its_id() {
    let world = World::new();

    let by_name = world.crates.by_name("std").expect("std");
    assert_eq!(by_name.krate(), world.std);
    assert_eq!(
        world
            .crates
            .get(world.app)
            .expect("app")
            .crate_name()
            .to_string(),
        "app"
    );
}

#[test]
fn an_unknown_crate_is_not_found() {
    let world = World::new();

    assert!(world.crates.by_name("serde").is_none());
    assert!(world.crates.get(a_third_crate()).is_none());
}

#[test]
fn a_definition_is_found_through_its_crate() {
    let world = World::new();

    let max = world.crates.definition(world.max).expect("max");
    assert_eq!(&*max.name, "max");
    let area = world.crates.definition(world.area).expect("area");
    assert_eq!(&*area.name, "area");
}

#[test]
fn two_crates_with_one_name_are_refused() {
    let mut crates = Crates::new();
    crates
        .add(empty_map(GlobalContext::new().root(), "lib"))
        .expect("first");

    let second = crates.add(empty_map(another_crate(), "lib"));

    assert!(matches!(second, Err(AddCrateError::DuplicateName(name)) if &*name == "lib"));
}

#[test]
fn two_crates_with_one_id_are_refused() {
    let mut crates = Crates::new();
    let krate = GlobalContext::new().root();
    crates.add(empty_map(krate, "one")).expect("first");

    let second = crates.add(empty_map(krate, "two"));

    assert!(matches!(second, Err(AddCrateError::DuplicateId)));
}
