use ast::{Import, ImportItem, ImportRoot, ImportTarget, Visibility};
use tokenizer::token::Ident;
use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    span::{FileId, Span},
};

use super::{Fixture, NewDefinitionExt, definition, line};
use crate::{ClashingDeclaration, CollectFaultKind, DefKind};

fn ident(file: FileId, name: &str, line_number: usize) -> Ident {
    Ident {
        span: line(file, line_number),
        str: SharedStr::new(name),
    }
}

fn import(
    root: ImportRoot,
    segments: Vec<Ident>,
    target: ImportTarget,
    alias: Option<Ident>,
) -> Import {
    let span: Span = segments
        .first()
        .map(|first| first.span)
        .unwrap_or_else(Span::new_error);
    Import {
        attributes: Default::default(),
        visibility: Visibility::Private,
        root,
        segments: Arr::from_vec(segments),
        target,
        alias,
        span,
    }
}

fn clashes(faults: &[crate::CollectFault]) -> Vec<(String, ClashingDeclaration)> {
    faults
        .iter()
        .filter_map(|fault| match &fault.kind {
            CollectFaultKind::PackageItemClash { name, declared } => {
                Some((name.to_string(), *declared))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn an_item_named_like_a_child_package_is_a_clash_at_the_item() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let file = fixture.file("src/main.sol");
    fixture.define(definition(DefKind::Function, "net", root, file).at(7));
    let (_, faults) = fixture.finish();

    assert_eq!(
        clashes(&faults),
        [("net".to_string(), ClashingDeclaration::Item)]
    );
    assert_eq!(faults[0].span, line(file, 7));
}

#[test]
fn a_type_clashes_with_a_package_as_well() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/shapes");
    let file = fixture.file("src/main.sol");
    fixture.define(definition(DefKind::Struct, "shapes", root, file));
    let (_, faults) = fixture.finish();

    assert_eq!(clashes(&faults).len(), 1);
}

#[test]
fn the_clash_does_not_depend_on_visibility() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let own = fixture.file("src/a.sol");
    let other = fixture.file("src/b.sol");
    fixture.define(definition(DefKind::Function, "net", root, own));
    fixture.define(definition(DefKind::Struct, "net", root, other).visible(Visibility::Pub));
    let (_, faults) = fixture.finish();

    assert_eq!(clashes(&faults).len(), 2);
}

#[test]
fn a_member_named_like_a_package_is_no_clash() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let file = fixture.file("src/main.sol");
    let owner = fixture.define(definition(DefKind::Struct, "Socket", root, file));
    fixture
        .builder
        .define_member(owner, definition(DefKind::Method, "net", root, file));
    fixture
        .builder
        .define_member(owner, definition(DefKind::Field, "net", root, file));
    let (_, faults) = fixture.finish();

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn only_the_packages_directly_below_count() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    let net = fixture.package("src/net");
    fixture.package("src/net/tcp");
    let main = fixture.file("src/main.sol");
    let inner = fixture.file("src/net/a.sol");
    // `tcp` is a grandchild of the root, but a child of `net`
    fixture.define(definition(DefKind::Function, "tcp", root, main));
    fixture.define(definition(DefKind::Function, "tcp", net, inner));
    let (_, faults) = fixture.finish();

    assert_eq!(clashes(&faults).len(), 1);
    assert_eq!(faults[0].span, line(inner, 1));
}

#[test]
fn an_item_named_like_the_tests_folder_clashes() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("tests");
    let file = fixture.file("src/main.sol");
    fixture.define(definition(DefKind::Function, "tests", root, file));
    let (_, faults) = fixture.finish();

    assert_eq!(clashes(&faults).len(), 1);
}

#[test]
fn a_package_import_binding_clashes_by_its_alias() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let file = fixture.file("src/main.sol");
    let target = ImportTarget::Package {
        name: ident(file, "queue", 1),
    };
    fixture.builder.add_import(
        root,
        file,
        import(
            ImportRoot::Crate,
            vec![ident(file, "work", 1), ident(file, "queue", 1)],
            target,
            Some(ident(file, "net", 4)),
        ),
    );
    let (_, faults) = fixture.finish();

    assert_eq!(
        clashes(&faults),
        [("net".to_string(), ClashingDeclaration::ImportBinding)]
    );
    assert_eq!(faults[0].span, line(file, 4));
}

#[test]
fn a_package_import_binding_without_alias_binds_its_last_name() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let file = fixture.file("src/main.sol");
    let target = ImportTarget::Package {
        name: ident(file, "net", 2),
    };
    fixture.builder.add_import(
        root,
        file,
        import(
            ImportRoot::External(ident(file, "lib", 2)),
            vec![ident(file, "net", 2)],
            target,
            None,
        ),
    );
    let (_, faults) = fixture.finish();

    assert_eq!(clashes(&faults).len(), 1);
    assert_eq!(faults[0].span, line(file, 2));
}

#[test]
fn a_group_item_binding_clashes_by_its_name_or_alias() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    fixture.package("src/db");
    let file = fixture.file("src/main.sol");
    let items = Arr::from_vec(vec![
        ImportItem {
            name: ident(file, "net", 3),
            alias: None,
        },
        ImportItem {
            name: ident(file, "connect", 3),
            alias: Some(ident(file, "db", 3)),
        },
        ImportItem {
            name: ident(file, "fine", 3),
            alias: None,
        },
    ]);
    fixture.builder.add_import(
        root,
        file,
        import(
            ImportRoot::Crate,
            vec![ident(file, "a", 3)],
            ImportTarget::Items { items, this: false },
            None,
        ),
    );
    let (_, faults) = fixture.finish();

    let mut names: Vec<_> = clashes(&faults).into_iter().map(|(name, _)| name).collect();
    names.sort();
    assert_eq!(names, ["db", "net"]);
}

#[test]
fn a_glob_import_is_exempt() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let file = fixture.file("src/main.sol");
    fixture.builder.add_import(
        root,
        file,
        import(
            ImportRoot::Crate,
            vec![ident(file, "net", 1)],
            ImportTarget::Glob,
            None,
        ),
    );
    let (_, faults) = fixture.finish();

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn an_import_only_clashes_with_the_packages_below_its_own_package() {
    let mut fixture = Fixture::new();
    fixture.package("src");
    let net = fixture.package("src/net");
    fixture.package("src/db");
    let file = fixture.file("src/net/a.sol");
    let target = ImportTarget::Package {
        name: ident(file, "db", 1),
    };
    fixture.builder.add_import(
        net,
        file,
        import(ImportRoot::Crate, vec![ident(file, "db", 1)], target, None),
    );
    let (_, faults) = fixture.finish();

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn clashes_and_duplicates_are_reported_together_in_source_order() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let file = fixture.file("src/main.sol");
    fixture.define(definition(DefKind::Function, "twice", root, file).at(2));
    fixture.define(definition(DefKind::Function, "twice", root, file).at(9));
    fixture.define(definition(DefKind::Function, "net", root, file).at(5));
    let (_, faults) = fixture.finish();

    let lines: Vec<_> = faults.iter().map(|fault| fault.span.start.line).collect();
    assert_eq!(lines, [5, 9]);
}

// ---- an import that binds the child package itself ----

#[test]
fn importing_the_child_package_itself_is_no_clash() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let file = fixture.file("src/main.sol");
    let target = ImportTarget::Package {
        name: ident(file, "net", 1),
    };
    fixture.builder.add_import(
        root,
        file,
        import(ImportRoot::Crate, vec![ident(file, "net", 1)], target, None),
    );
    let (_, faults) = fixture.finish();

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_local_import_of_the_child_package_is_no_clash() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let file = fixture.file("src/main.sol");
    let target = ImportTarget::Package {
        name: ident(file, "net", 1),
    };
    fixture.builder.add_import(
        root,
        file,
        import(
            ImportRoot::Local { up: 0 },
            vec![ident(file, "net", 1)],
            target,
            None,
        ),
    );
    let (_, faults) = fixture.finish();

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_group_item_that_is_the_child_package_is_no_clash() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let file = fixture.file("src/main.sol");
    let items = Arr::from_vec(vec![ImportItem {
        name: ident(file, "net", 1),
        alias: None,
    }]);
    fixture.builder.add_import(
        root,
        file,
        import(
            ImportRoot::Crate,
            vec![],
            ImportTarget::Items { items, this: false },
            None,
        ),
    );
    let (_, faults) = fixture.finish();

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn the_child_package_under_its_own_name_with_an_alias_is_no_clash() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let file = fixture.file("src/main.sol");
    let target = ImportTarget::Package {
        name: ident(file, "net", 1),
    };
    fixture.builder.add_import(
        root,
        file,
        import(
            ImportRoot::Crate,
            vec![ident(file, "net", 1)],
            target,
            Some(ident(file, "net", 1)),
        ),
    );
    let (_, faults) = fixture.finish();

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_grandchild_of_the_root_imported_from_its_parent_package_is_no_clash() {
    let mut fixture = Fixture::new();
    fixture.package("src");
    let net = fixture.package("src/net");
    fixture.package("src/net/tcp");
    let file = fixture.file("src/net/a.sol");
    let target = ImportTarget::Package {
        name: ident(file, "tcp", 1),
    };
    fixture.builder.add_import(
        net,
        file,
        import(
            ImportRoot::Crate,
            vec![ident(file, "net", 1), ident(file, "tcp", 1)],
            target,
            None,
        ),
    );
    let (_, faults) = fixture.finish();

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn another_package_imported_under_the_name_of_a_child_is_still_a_clash() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    fixture.package("src/work/net");
    let file = fixture.file("src/main.sol");
    let target = ImportTarget::Package {
        name: ident(file, "net", 2),
    };
    fixture.builder.add_import(
        root,
        file,
        import(
            ImportRoot::Crate,
            vec![ident(file, "work", 2), ident(file, "net", 2)],
            target,
            None,
        ),
    );
    let (_, faults) = fixture.finish();

    assert_eq!(clashes(&faults).len(), 1);
}

#[test]
fn an_item_of_another_package_imported_under_the_name_of_a_child_is_still_a_clash() {
    let mut fixture = Fixture::new();
    let root = fixture.package("src");
    fixture.package("src/net");
    let file = fixture.file("src/main.sol");
    let items = Arr::from_vec(vec![ImportItem {
        name: ident(file, "connect", 3),
        alias: Some(ident(file, "net", 3)),
    }]);
    fixture.builder.add_import(
        root,
        file,
        import(
            ImportRoot::Crate,
            vec![ident(file, "work", 3)],
            ImportTarget::Items { items, this: false },
            None,
        ),
    );
    let (_, faults) = fixture.finish();

    assert_eq!(clashes(&faults).len(), 1);
}
