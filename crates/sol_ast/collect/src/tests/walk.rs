//! The walk over parsed source. The sources are real sol text, parsed by the real parser.

use std::path::{Path, PathBuf};

use ast::{GlobalContext, Visibility};
use utils::collections::shared_str::SharedStrFactory;

use crate::{
    CollectFault, CollectFaultKind, DefId, DefKind, DefMap, Namespace, PackageIndex, SourceUnit,
    collect_crate,
};

/// Parses `(path, text)` pairs in order and collects them as the crate `app`. The package of a file is its folder.
fn collect(sources: &[(&str, &str)]) -> (DefMap, Vec<CollectFault>) {
    let mut context = GlobalContext::new();
    let mut factory = SharedStrFactory::new();
    let crate_id = context.root();

    let mut files = vec![];
    for (path, text) in sources {
        let id = context.root_crate_mut().insert_file(*path);
        let file = parser::parse_file(text.as_bytes(), id, crate_id, &mut context, &mut factory)
            .unwrap_or_else(|fault| panic!("{path} does not parse: {fault:?}"));
        files.push((PathBuf::from(path), file));
    }
    let parse_faults = &context.root_crate().faults;
    assert!(parse_faults.is_empty(), "{parse_faults:?}");

    let units = files.iter().map(|(path, file)| SourceUnit {
        package: path.parent().expect("a folder"),
        file,
    });
    collect_crate(context.root_crate(), "app", units)
}

fn one(source: &str) -> DefMap {
    let (map, faults) = collect(&[("src/main.sol", source)]);
    assert!(faults.is_empty(), "{faults:?}");
    map
}

fn paths(map: &DefMap) -> Vec<String> {
    map.definitions()
        .iter()
        .map(|definition| definition.path.to_string())
        .collect()
}

fn kinds(map: &DefMap) -> Vec<DefKind> {
    map.definitions()
        .iter()
        .map(|definition| definition.kind)
        .collect()
}

fn root(map: &DefMap) -> PackageIndex {
    map.package_of_folder(Path::new("src"))
        .expect("root package")
}

fn only(map: &DefMap, namespace: Namespace, name: &str) -> DefId {
    let found = map.named(root(map), namespace, name);
    assert_eq!(found.len(), 1, "{name}: {found:?}");
    found[0]
}

#[test]
fn every_kind_of_item_is_defined_in_its_namespace() {
    let map = one("
        struct Point(x int)
        union Shape(Empty, Circle(int))
        enum Color(Red, Green)
        trait Describe { name(&this) str }
        run() {}
        const LIMIT := 10
    ");

    assert_eq!(
        paths(&map)
            .iter()
            .filter(|path| path.matches('.').count() == 1 && !path.contains("::"))
            .cloned()
            .collect::<Vec<_>>(),
        [
            "app.Point",
            "app.Shape",
            "app.Color",
            "app.Describe",
            "app.run",
            "app.LIMIT"
        ]
    );

    let kind = |namespace, name| {
        map.definition(only(&map, namespace, name))
            .expect("def")
            .kind
    };
    assert_eq!(kind(Namespace::Type, "Point"), DefKind::Struct);
    assert_eq!(kind(Namespace::Type, "Shape"), DefKind::Union);
    assert_eq!(kind(Namespace::Type, "Color"), DefKind::Enum);
    assert_eq!(kind(Namespace::Type, "Describe"), DefKind::Trait);
    assert_eq!(kind(Namespace::Value, "run"), DefKind::Function);
    assert_eq!(kind(Namespace::Value, "LIMIT"), DefKind::Constant);
}

#[test]
fn the_visibility_of_an_item_is_kept() {
    let map = one("
        struct Hidden(a int)
        pub struct Open(a int)
        pub(this) struct Package(a int)
        pub(crate) struct Crate(a int)
    ");

    let visibility = |name| {
        map.definition(only(&map, Namespace::Type, name))
            .expect("def")
            .visibility
    };
    assert_eq!(visibility("Hidden"), Visibility::Private);
    assert_eq!(visibility("Open"), Visibility::Pub);
    assert_eq!(visibility("Package"), Visibility::PubThis);
    assert_eq!(visibility("Crate"), Visibility::PubCrate);
}

#[test]
fn the_fields_of_a_struct_are_members_with_their_own_visibility() {
    let map = one("struct Data(text str, pub shown int, pub(crate) shared int)");

    let data = only(&map, Namespace::Type, "Data");
    let fields: Vec<_> = map
        .members_of(data)
        .iter()
        .map(|id| map.definition(*id).expect("field"))
        .collect();
    let described: Vec<_> = fields
        .iter()
        .map(|field| (field.name.to_string(), field.kind, field.visibility))
        .collect();
    assert_eq!(
        described,
        [
            ("text".to_string(), DefKind::Field, Visibility::Private),
            ("shown".to_string(), DefKind::Field, Visibility::Pub),
            ("shared".to_string(), DefKind::Field, Visibility::PubCrate),
        ]
    );
    assert_eq!(fields[0].path.to_string(), "app.Data::text");
    assert_eq!(fields[0].parent, Some(data));
}

#[test]
fn the_variants_of_an_enum_and_a_union_are_members() {
    let map = one("
        pub enum Color(Red, Green)
        union Shape(Empty, Circle(int))
    ");

    let color = only(&map, Namespace::Type, "Color");
    let shape = only(&map, Namespace::Type, "Shape");
    let names = |parent| -> Vec<String> {
        map.members_of(parent)
            .iter()
            .map(|id| map.definition(*id).expect("variant").path.to_string())
            .collect()
    };
    assert_eq!(names(color), ["app.Color::Red", "app.Color::Green"]);
    assert_eq!(names(shape), ["app.Shape::Empty", "app.Shape::Circle"]);

    let red = map.definition(map.members_of(color)[0]).expect("red");
    assert_eq!(red.kind, DefKind::Variant);
    assert_eq!(
        red.visibility,
        Visibility::Pub,
        "a variant is as visible as its enum"
    );
    let empty = map.definition(map.members_of(shape)[0]).expect("empty");
    assert_eq!(empty.visibility, Visibility::Private);
}

#[test]
fn the_methods_of_a_trait_are_trait_methods() {
    let map = one("trait Describe {\n name(&this) str\n describe(&this) str => \"none\"\n}");

    let describe = only(&map, Namespace::Type, "Describe");
    let members: Vec<_> = map
        .members_of(describe)
        .iter()
        .map(|id| map.definition(*id).expect("method"))
        .map(|method| (method.path.to_string(), method.kind))
        .collect();
    assert_eq!(
        members,
        [
            ("app.Describe::name".to_string(), DefKind::TraitMethod),
            ("app.Describe::describe".to_string(), DefKind::TraitMethod),
        ]
    );
}

#[test]
fn methods_and_casts_belong_to_their_type() {
    let map = one("
        struct Counter(count uint)
        pub Counter::reset(&mut this) { this.count = 0 }
        Counter::{
            peek(&this) uint => this.count
            This.(count uint) => This{count}
        }
    ");

    let counter = only(&map, Namespace::Type, "Counter");
    let members: Vec<_> = map
        .members_of(counter)
        .iter()
        .map(|id| map.definition(*id).expect("member"))
        .map(|member| (member.name.to_string(), member.kind))
        .collect();
    assert_eq!(members[0], ("count".to_string(), DefKind::Field));
    assert_eq!(members[1], ("reset".to_string(), DefKind::Method));
    assert_eq!(members[2], ("peek".to_string(), DefKind::Method));
    assert_eq!(members[3].1, DefKind::Cast);
    assert!(map.unattached().is_empty());

    let reset = map.definition(map.members_of(counter)[1]).expect("reset");
    assert_eq!(reset.visibility, Visibility::Pub);
    assert_eq!(reset.path.to_string(), "app.Counter::reset");
}

#[test]
fn a_method_may_come_before_its_type() {
    let map = one("
        Counter::reset(&mut this) { this.count = 0 }
        struct Counter(count uint)
    ");

    let counter = only(&map, Namespace::Type, "Counter");
    assert_eq!(map.members_of(counter).len(), 2);
    assert!(map.unattached().is_empty());
}

#[test]
fn a_method_in_another_file_of_the_package_belongs_to_the_type() {
    let (map, faults) = collect(&[
        ("src/types.sol", "pub(this) struct Counter(count uint)"),
        (
            "src/methods.sol",
            "Counter::reset(&mut this) { this.count = 0 }",
        ),
    ]);

    assert!(faults.is_empty());
    let counter = only(&map, Namespace::Type, "Counter");
    let reset = map.members_of(counter)[1];
    let definition = map.definition(reset).expect("reset");
    assert_eq!(definition.name.to_string(), "reset");
    assert_ne!(definition.file, map.definition(counter).expect("type").file);
    assert!(map.unattached().is_empty());
}

#[test]
fn a_type_private_to_another_file_cannot_be_given_methods() {
    let (map, _) = collect(&[
        ("src/types.sol", "struct Counter(count uint)"),
        (
            "src/methods.sol",
            "Counter::reset(&mut this) { this.count = 0 }",
        ),
    ]);

    assert_eq!(map.unattached().len(), 1);
    let counter = only(&map, Namespace::Type, "Counter");
    assert_eq!(map.members_of(counter).len(), 1, "only its field");
}

#[test]
fn a_generic_head_gives_the_methods_to_the_generic_type() {
    let map = one("
        struct Holder<T>(value T)
        Holder<T>::{
            get(&this) &T => &this.value
        }
    ");

    let holder = only(&map, Namespace::Type, "Holder");
    assert_eq!(map.members_of(holder).len(), 2);
    assert!(map.unattached().is_empty());
}

#[test]
fn a_method_on_a_primitive_is_left_for_the_next_stage() {
    let map = one("u8::maximum() u8 => 255");

    assert_eq!(map.unattached().len(), 1);
    let unattached = &map.unattached()[0];
    let definition = map.definition(unattached.id).expect("method");
    assert_eq!(definition.kind, DefKind::Method);
    assert_eq!(definition.parent, None);
    assert_eq!(definition.path.to_string(), "app.u8::maximum");
}

#[test]
fn a_method_on_a_type_of_another_package_is_left_for_the_next_stage() {
    let (map, _) = collect(&[
        ("src/main.sol", "main() {}"),
        ("src/net/client.sol", "pub struct Client(id int)"),
        ("src/ext.sol", "Client::describe(&this) str => \"\""),
    ]);

    assert_eq!(map.unattached().len(), 1);
    let id = map.unattached()[0].id;
    assert_eq!(
        map.path(id).expect("path").to_string(),
        "app.Client::describe"
    );
}

#[test]
fn items_in_a_subfolder_are_in_their_own_package() {
    let (map, faults) = collect(&[
        ("src/main.sol", "main() {}"),
        ("src/net/client.sol", "pub struct Client(id int)"),
        ("src/net/tcp/socket.sol", "pub struct Socket(id int)"),
    ]);

    assert!(faults.is_empty());
    assert_eq!(
        paths(&map)
            .into_iter()
            .filter(|path| !path.contains("::"))
            .collect::<Vec<_>>(),
        ["app.main", "app.net.Client", "app.net.tcp.Socket"]
    );
    let net = map.package_of_folder(Path::new("src/net")).expect("net");
    assert_eq!(map.named(net, Namespace::Type, "Client").len(), 1);
}

#[test]
fn ids_follow_the_order_of_the_files_then_the_order_of_the_items() {
    let (map, _) = collect(&[
        ("src/main.sol", "main() {}"),
        ("src/a.sol", "struct First(x int)\nsecond() {}"),
    ]);

    assert_eq!(
        paths(&map),
        ["app.main", "app.First", "app.First::x", "app.second"]
    );
    let indices: Vec<u32> = map.definitions().iter().map(|def| def.id.index).collect();
    assert_eq!(indices, [0, 1, 2, 3]);
}

#[test]
fn the_same_sources_give_the_same_map() {
    let sources = [
        ("src/main.sol", "main() {}\nstruct Point(x int, y int)"),
        ("src/b.sol", "Point::length(&this) int => 1"),
    ];
    let (first, _) = collect(&sources);
    let (second, _) = collect(&sources);

    assert_eq!(paths(&first), paths(&second));
    assert_eq!(kinds(&first), kinds(&second));
}

#[test]
fn functions_inside_a_body_are_not_definitions_of_the_package() {
    let map = one("outer() {\n inner() {}\n}");

    assert_eq!(paths(&map), ["app.outer"]);
}

#[test]
fn imports_are_recorded_per_file() {
    let (map, _) = collect(&[
        ("src/main.sol", "import crate.net\nmain() {}"),
        (
            "src/other.sol",
            "import (\n crate.a\n crate.b\n)\nother() {}",
        ),
    ]);

    let files: Vec<_> = map.imports().iter().map(|record| record.file).collect();
    assert_eq!(files.len(), 3);
    assert_eq!(files[1], files[2]);
    assert_ne!(files[0], files[1]);
}

#[test]
fn a_name_defined_in_two_files_of_a_package_is_a_fault() {
    let (_, faults) = collect(&[
        ("src/a.sol", "pub(this) helper() {}"),
        ("src/b.sol", "pub(this) helper() {}"),
    ]);

    assert_eq!(faults.len(), 1);
    assert!(matches!(
        &faults[0].kind,
        CollectFaultKind::DuplicateItem { name, .. } if &**name == "helper"
    ));
}

#[test]
fn private_helpers_with_one_name_in_two_files_are_fine() {
    let (_, faults) = collect(&[("src/a.sol", "helper() {}"), ("src/b.sol", "helper() {}")]);

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_struct_and_a_function_of_one_name_are_fine() {
    let map = one("struct Point(x int)\nPoint() {}");

    assert_eq!(map.named(root(&map), Namespace::Type, "Point").len(), 1);
    assert_eq!(map.named(root(&map), Namespace::Value, "Point").len(), 1);
}
