use std::path::Path;

use ast::Visibility;

use super::{Fixture, NewDefinitionExt, another_crate, definition};
use crate::{DefId, DefKind, Namespace};

#[test]
fn ids_follow_the_order_of_the_definitions() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");

    let first = fixture.define(definition(DefKind::Function, "main", package, file));
    let second = fixture.define(definition(DefKind::Struct, "Point", package, file));
    let third = fixture.define(definition(DefKind::Constant, "ORIGIN", package, file));

    assert_eq!([first.index, second.index, third.index], [0, 1, 2]);
    assert_eq!(first.krate, fixture.krate);

    let (map, faults) = fixture.finish();
    assert!(faults.is_empty());
    let names: Vec<&str> = map.definitions().iter().map(|def| &*def.name).collect();
    assert_eq!(names, ["main", "Point", "ORIGIN"]);
    assert_eq!(map.definition(second).expect("exists").id, second);
}

#[test]
fn the_same_input_gives_the_same_ids() {
    let build = || {
        let mut fixture = Fixture::new();
        let package = fixture.package("src");
        let file = fixture.file("src/main.sol");
        let ids = [
            fixture.define(definition(DefKind::Function, "a", package, file)),
            fixture.define(definition(DefKind::Function, "b", package, file)),
        ];
        let (map, _) = fixture.finish();
        let paths: Vec<String> = ids
            .iter()
            .map(|id| map.path(*id).expect("path").to_string())
            .collect();
        (ids.map(|id| id.index), paths)
    };

    assert_eq!(build(), build());
}

#[test]
fn an_id_of_another_crate_or_past_the_end_is_not_found() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    let id = fixture.define(definition(DefKind::Function, "main", package, file));
    let (map, _) = fixture.finish();

    assert!(map.definition(id).is_some());
    assert!(map.definition(DefId { index: 99, ..id }).is_none());

    // ids carry their crate: a map only answers for its own
    let foreign = DefId {
        krate: another_crate(),
        index: id.index,
    };
    assert!(map.definition(foreign).is_none());
    assert!(map.path(foreign).is_none());
}

#[test]
fn a_folder_is_one_package_however_often_it_is_asked_for() {
    let mut fixture = Fixture::new();
    let first = fixture.package("src/net");
    let again = fixture.package("src/net");
    let other = fixture.package("src");

    assert_eq!(first, again);
    assert_ne!(first, other);
    let (map, _) = fixture.finish();
    assert_eq!(map.packages().len(), 2);
    assert_eq!(map.package_of_folder(Path::new("src/net")), Some(first));
    assert_eq!(map.package_of_folder(Path::new("src/missing")), None);
}

#[test]
fn the_root_package_has_no_name_and_the_others_have_their_folders() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let net = fixture.package("src/net");
    let tcp = fixture.package("src/net/tcp");
    let tests = fixture.package("tests");
    let (map, _) = fixture.finish();

    let names = |package| -> Vec<String> {
        map.package(package)
            .names
            .iter()
            .map(|name| name.to_string())
            .collect()
    };
    assert!(names(root).is_empty());
    assert_eq!(names(net), ["net"]);
    assert_eq!(names(tcp), ["net", "tcp"]);
    assert_eq!(names(tests), ["tests"]);
}

#[test]
fn an_item_path_has_the_crate_the_package_and_the_name() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let net = fixture.package("src/net");
    let main_file = fixture.file("src/main.sol");
    let net_file = fixture.file("src/net/client.sol");

    let main = fixture.define(definition(DefKind::Function, "main", root, main_file));
    let client = fixture.define(definition(DefKind::Struct, "Client", net, net_file));
    let (map, _) = fixture.finish();

    assert_eq!(map.path(main).expect("path").to_string(), "app.main");
    assert_eq!(
        map.path(client).expect("path").to_string(),
        "app.net.Client"
    );
}

#[test]
fn a_member_knows_its_parent_and_its_path() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/shapes.sol");

    let point = fixture.define(definition(DefKind::Struct, "Point", package, file));
    let x = fixture.member(point, definition(DefKind::Field, "x", package, file));
    let y = fixture.member(point, definition(DefKind::Field, "y", package, file));
    let length = fixture.member(point, definition(DefKind::Method, "length", package, file));
    let (map, faults) = fixture.finish();

    assert!(faults.is_empty());
    assert_eq!(map.members_of(point), [x, y, length]);
    assert_eq!(map.definition(x).expect("x").parent, Some(point));
    assert_eq!(
        map.path(length).expect("path").to_string(),
        "app.Point::length"
    );
    assert!(map.members_of(x).is_empty());
}

#[test]
fn a_member_can_be_in_another_file_and_another_package_than_its_parent() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let net = fixture.package("src/net");
    let types = fixture.file("src/types.sol");
    let extra = fixture.file("src/net/extra.sol");

    let client = fixture.define(definition(DefKind::Struct, "Client", root, types));
    let method = fixture.member(
        client,
        definition(DefKind::Method, "connect", net, extra).visible(Visibility::Pub),
    );
    let (map, _) = fixture.finish();

    let definition = map.definition(method).expect("method");
    assert_eq!(definition.package, net);
    assert_eq!(definition.file, extra);
    assert_eq!(definition.parent, Some(client));
    assert_eq!(
        map.path(method).expect("path").to_string(),
        "app.Client::connect"
    );
}

#[test]
fn a_member_is_in_no_namespace() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/shapes.sol");
    let point = fixture.define(definition(DefKind::Struct, "Point", package, file));
    fixture.member(point, definition(DefKind::Field, "x", package, file));
    let (map, _) = fixture.finish();

    assert!(map.named(package, Namespace::Value, "x").is_empty());
    assert!(map.named(package, Namespace::Type, "x").is_empty());
    assert_eq!(map.names_in(package, Namespace::Type).len(), 1);
}

#[test]
fn impl_blocks_are_listed_apart_and_numbered_per_parent() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/shapes.sol");
    let point = fixture.define(definition(DefKind::Struct, "Point", package, file));

    let first = fixture.impl_block(Some(point), package, file);
    let second = fixture.impl_block(Some(point), package, file);
    let free = fixture.impl_block(None, package, file);
    let (map, _) = fixture.finish();

    assert_eq!(map.impls(), [first, second, free]);
    assert_eq!(
        map.path(first).expect("path").to_string(),
        "app.Point::{impl#0}"
    );
    assert_eq!(
        map.path(second).expect("path").to_string(),
        "app.Point::{impl#1}"
    );
    assert_eq!(map.path(free).expect("path").to_string(), "app::{impl#0}");
    assert!(
        map.names_in(package, Namespace::Type)
            .iter()
            .all(|name| &**name == "Point")
    );
    assert_eq!(map.named_definitions().count(), 1);
    assert_eq!(map.definitions().len(), 4);
}

#[test]
fn the_kinds_know_their_namespace() {
    use DefKind::*;
    for kind in [Struct, Union, Enum, Trait, TypeAlias] {
        assert_eq!(kind.namespace(), Some(Namespace::Type), "{kind:?}");
        assert!(kind.is_item() && !kind.is_member());
    }
    for kind in [Function, Constant, Global] {
        assert_eq!(kind.namespace(), Some(Namespace::Value), "{kind:?}");
        assert!(kind.is_item());
    }
    for kind in [Method, Cast, TraitMethod, AssociatedType, Field, Variant] {
        assert_eq!(kind.namespace(), None, "{kind:?}");
        assert!(kind.is_member() && !kind.is_item());
    }
    assert_eq!(Impl.namespace(), None);
    assert!(!Impl.is_member() && !Impl.is_item());
}

#[test]
fn the_typed_kinds_agree_with_the_kinds_they_stand_for() {
    use crate::{ItemKind, MemberKind};

    for kind in [
        ItemKind::Struct,
        ItemKind::Union,
        ItemKind::Enum,
        ItemKind::Trait,
        ItemKind::TypeAlias,
        ItemKind::Function,
        ItemKind::Constant,
        ItemKind::Global,
    ] {
        let kind_in_map = DefKind::from(kind);
        assert_eq!(kind_in_map.namespace(), Some(kind.namespace()), "{kind:?}");
        assert!(kind_in_map.is_item());
    }
    for kind in [
        MemberKind::Method,
        MemberKind::Cast,
        MemberKind::TraitMethod,
        MemberKind::AssociatedType,
        MemberKind::Field,
        MemberKind::Variant,
        MemberKind::ImplMethod,
    ] {
        assert!(DefKind::from(kind).is_member(), "{kind:?}");
    }
}

#[test]
fn a_definition_of_the_wrong_kind_is_not_an_item_or_a_member() {
    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");

    assert!(
        definition(DefKind::Field, "x", package, file)
            .into_item()
            .is_none()
    );
    assert!(
        definition(DefKind::Function, "f", package, file)
            .into_member()
            .is_none()
    );
    assert!(
        definition(DefKind::Impl, "", package, file)
            .into_item()
            .is_none()
    );
    assert!(
        definition(DefKind::Impl, "", package, file)
            .into_member()
            .is_none()
    );
}

#[test]
fn a_member_of_a_parent_that_is_not_in_the_map_is_a_fault_not_a_panic() {
    use crate::{CollectFaultTag, DefMapBuilder};
    use utils::collections::shared_str::SharedStr;

    // an id of another builder: past the end of this one, and of another crate
    let mut other = Fixture::new();
    let other_package = other.package("src");
    let other_file = other.file("src/other.sol");
    other.define(definition(DefKind::Struct, "A", other_package, other_file));
    let foreign = other.define(definition(DefKind::Struct, "B", other_package, other_file));

    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    let member = fixture.member(foreign, definition(DefKind::Field, "x", package, file));
    let (map, faults) = fixture.finish();

    let tags: Vec<_> = faults.iter().map(|fault| fault.kind.tag()).collect();
    assert_eq!(tags, [CollectFaultTag::Internal]);
    // not lost: it is defined, without an owner
    assert_eq!(map.definition(member).expect("defined").parent(), None);

    let mut foreign_crate = DefMapBuilder::new(another_crate(), SharedStr::new("lib"));
    let lib_package = foreign_crate.package(std::path::Path::new("src"));
    let lib_item = foreign_crate.define(
        definition(DefKind::Struct, "C", lib_package, other_file)
            .into_item()
            .expect("item"),
    );

    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    fixture.member(lib_item, definition(DefKind::Field, "x", package, file));
    let (_, faults) = fixture.finish();
    let tags: Vec<_> = faults.iter().map(|fault| fault.kind.tag()).collect();
    assert_eq!(tags, [CollectFaultTag::Internal]);
}

#[test]
fn imports_are_kept_with_their_file_and_package() {
    use ast::{Import, ImportRoot, ImportTarget};
    use utils::{collections::array::Arr, span::Span};

    let mut fixture = Fixture::new();
    let package = fixture.package("src");
    let file = fixture.file("src/main.sol");
    let import = Import {
        attributes: Default::default(),
        visibility: Visibility::Private,
        root: ImportRoot::Crate,
        segments: Arr::new(),
        target: ImportTarget::Glob,
        alias: None,
        span: Span::new_error(),
    };
    fixture.builder.add_import(package, file, import);
    let (map, _) = fixture.finish();

    assert_eq!(map.imports().len(), 1);
    assert_eq!(map.imports()[0].file, file);
    assert_eq!(map.imports()[0].package, package);
}
