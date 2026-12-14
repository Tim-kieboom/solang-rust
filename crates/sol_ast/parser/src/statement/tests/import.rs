use ::utils::{collections::shared_str::SharedStrFactory, span::FileId};
use ast::{GlobalContext, ImportRoot, ImportTarget, PackageId, StatementKind};

use crate::parse;

/// Comparable view of an import.
#[derive(Debug, PartialEq)]
struct Imp {
    root: Root,
    segments: Vec<&'static str>,
    target: Target,
    alias: Option<&'static str>,
}

#[derive(Debug, PartialEq)]
enum Root {
    Crate,
    Local(usize),
    External(&'static str),
}

#[derive(Debug, PartialEq)]
enum Target {
    Glob,
    Package(&'static str),
    Items {
        this: bool,
        items: Vec<(&'static str, Option<&'static str>)>,
    },
}

struct Parsed {
    imports: Vec<OwnedImp>,
    item_count: usize,
    import_statements: usize,
    faults: Vec<String>,
}

/// Same shape as `Imp` but with owned strings (what the parser produces).
#[derive(Debug, PartialEq)]
struct OwnedImp {
    root: OwnedRoot,
    segments: Vec<String>,
    target: OwnedTarget,
    alias: Option<String>,
}
#[derive(Debug, PartialEq)]
enum OwnedRoot {
    Crate,
    Local(usize),
    External(String),
}
#[derive(Debug, PartialEq)]
enum OwnedTarget {
    Glob,
    Package(String),
    Items {
        this: bool,
        items: Vec<(String, Option<String>)>,
    },
}

fn parse_source(src: &str) -> Parsed {
    let mut context = GlobalContext::new();
    let crate_id = context.root();
    let mut factory = SharedStrFactory::new();

    let file = parse(
        src.as_bytes(),
        FileId::ERROR,
        PackageId::ERROR,
        crate_id,
        &mut context,
        &mut factory,
    )
    .unwrap_or_else(|fault| panic!("parse failed for {src:?}: {fault:?}"));

    let krate = context.root_crate();
    let import_statements = file
        .items
        .iter()
        .filter(|id| {
            matches!(
                krate.statements.get(**id).unwrap().kind,
                StatementKind::Import
            )
        })
        .count();

    let imports = file
        .imports
        .iter()
        .map(|import| OwnedImp {
            root: match &import.root {
                ImportRoot::Crate => OwnedRoot::Crate,
                ImportRoot::Local { up } => OwnedRoot::Local(*up),
                ImportRoot::External(name) => OwnedRoot::External(name.str.to_string()),
            },
            segments: import.segments.iter().map(|s| s.str.to_string()).collect(),
            target: match &import.target {
                ImportTarget::Glob => OwnedTarget::Glob,
                ImportTarget::Package { name } => OwnedTarget::Package(name.str.to_string()),
                ImportTarget::Items { items, this } => OwnedTarget::Items {
                    this: *this,
                    items: items
                        .iter()
                        .map(|item| {
                            (
                                item.name.str.to_string(),
                                item.alias.as_ref().map(|a| a.str.to_string()),
                            )
                        })
                        .collect(),
                },
            },
            alias: import.alias.as_ref().map(|a| a.str.to_string()),
        })
        .collect();

    Parsed {
        imports,
        item_count: file.items.len(),
        import_statements,
        faults: krate.faults.iter().map(|f| f.kind.to_string()).collect(),
    }
}

/// Parse `src`, require no faults, and compare against the expected imports.
fn assert_imports(src: &str, expected: Vec<Imp>) {
    let parsed = parse_source(src);

    assert!(
        parsed.faults.is_empty(),
        "unexpected faults for {src:?}: {:?}",
        parsed.faults
    );
    let expected: Vec<OwnedImp> = expected
        .into_iter()
        .map(|imp| OwnedImp {
            root: match imp.root {
                Root::Crate => OwnedRoot::Crate,
                Root::Local(up) => OwnedRoot::Local(up),
                Root::External(n) => OwnedRoot::External(n.to_string()),
            },
            segments: imp.segments.iter().map(|s| s.to_string()).collect(),
            target: match imp.target {
                Target::Glob => OwnedTarget::Glob,
                Target::Package(n) => OwnedTarget::Package(n.to_string()),
                Target::Items { this, items } => OwnedTarget::Items {
                    this,
                    items: items
                        .into_iter()
                        .map(|(n, a)| (n.to_string(), a.map(str::to_string)))
                        .collect(),
                },
            },
            alias: imp.alias.map(str::to_string),
        })
        .collect();
    assert_eq!(parsed.imports, expected, "source: {src:?}");
}

fn package(root: Root, segments: &[&'static str], name: &'static str) -> Imp {
    Imp {
        root,
        segments: segments.to_vec(),
        target: Target::Package(name),
        alias: None,
    }
}

// ---------- empty / trivial files ----------

#[test]
fn empty_file_has_no_items_imports_or_faults() {
    let parsed = parse_source("");

    assert_eq!(parsed.item_count, 0);
    assert!(parsed.imports.is_empty());
    assert!(parsed.faults.is_empty());
}

#[test]
fn only_blank_lines_and_comments_has_no_items() {
    let parsed = parse_source("\n\n// comment\n/* block */\n\n");

    assert_eq!(parsed.item_count, 0);
    assert!(parsed.faults.is_empty());
}

// ---------- single imports ----------

#[test]
fn import_crate_package() {
    assert_imports(
        "import crate.net",
        vec![package(Root::Crate, &["net"], "net")],
    );
}

#[test]
fn import_nested_package_keeps_every_segment() {
    assert_imports(
        "import crate.net.http.client",
        vec![package(Root::Crate, &["net", "http", "client"], "client")],
    );
}

#[test]
fn import_with_trailing_newline() {
    assert_imports(
        "import crate.net\n",
        vec![package(Root::Crate, &["net"], "net")],
    );
}

#[test]
fn import_external_crate_package() {
    assert_imports(
        "import ext.net",
        vec![package(Root::External("ext"), &["net"], "net")],
    );
}

#[test]
fn import_local_child_package() {
    assert_imports(
        "import .net",
        vec![package(Root::Local(0), &["net"], "net")],
    );
}

#[test]
fn import_with_alias() {
    assert_imports(
        "import crate.net as n",
        vec![Imp {
            root: Root::Crate,
            segments: vec!["net"],
            target: Target::Package("net"),
            alias: Some("n"),
        }],
    );
}

#[test]
fn import_glob() {
    assert_imports(
        "import crate.net.*",
        vec![Imp {
            root: Root::Crate,
            segments: vec!["net"],
            target: Target::Glob,
            alias: None,
        }],
    );
}

// ---------- item lists ----------

#[test]
fn import_items_in_braces() {
    assert_imports(
        "import crate.net.{a, b}",
        vec![Imp {
            root: Root::Crate,
            segments: vec!["net"],
            target: Target::Items {
                this: false,
                items: vec![("a", None), ("b", None)],
            },
            alias: None,
        }],
    );
}

#[test]
fn import_item_with_alias() {
    assert_imports(
        "import crate.net.{a as x, b}",
        vec![Imp {
            root: Root::Crate,
            segments: vec!["net"],
            target: Target::Items {
                this: false,
                items: vec![("a", Some("x")), ("b", None)],
            },
            alias: None,
        }],
    );
}

#[test]
fn import_items_with_this_marks_the_package_itself() {
    assert_imports(
        "import crate.net.{this, a}",
        vec![Imp {
            root: Root::Crate,
            segments: vec!["net"],
            target: Target::Items {
                this: true,
                items: vec![("a", None)],
            },
            alias: None,
        }],
    );
}

#[test]
fn import_items_allows_trailing_comma() {
    assert_imports(
        "import crate.net.{a, b,}",
        vec![Imp {
            root: Root::Crate,
            segments: vec!["net"],
            target: Target::Items {
                this: false,
                items: vec![("a", None), ("b", None)],
            },
            alias: None,
        }],
    );
}

#[test]
fn import_single_item() {
    assert_imports(
        "import crate.net.{a}",
        vec![Imp {
            root: Root::Crate,
            segments: vec!["net"],
            target: Target::Items {
                this: false,
                items: vec![("a", None)],
            },
            alias: None,
        }],
    );
}

// ---------- multi import blocks ----------

#[test]
fn multi_import_block_yields_one_import_per_line() {
    assert_imports(
        "import (\n    crate.a\n    crate.b\n)",
        vec![
            package(Root::Crate, &["a"], "a"),
            package(Root::Crate, &["b"], "b"),
        ],
    );
}

#[test]
fn multi_import_block_may_contain_item_lists() {
    assert_imports(
        "import (\n    crate.a\n    crate.b.{this, f, g as h}\n)",
        vec![
            package(Root::Crate, &["a"], "a"),
            Imp {
                root: Root::Crate,
                segments: vec!["b"],
                target: Target::Items {
                    this: true,
                    items: vec![("f", None), ("g", Some("h"))],
                },
                alias: None,
            },
        ],
    );
}

#[test]
fn multi_import_block_on_one_line_is_not_supported_without_newlines() {
    // entries are separated by newlines; two paths on one line are a fault
    let parsed = parse_source("import (crate.a crate.b)");

    assert!(!parsed.faults.is_empty());
}

#[test]
fn multi_import_block_accepts_blank_lines_between_entries() {
    assert_imports(
        "import (\n\n    crate.a\n\n    crate.b\n\n)",
        vec![
            package(Root::Crate, &["a"], "a"),
            package(Root::Crate, &["b"], "b"),
        ],
    );
}

// ---------- several import statements ----------

#[test]
fn consecutive_import_statements_are_all_collected() {
    assert_imports(
        "import crate.a\nimport crate.b\nimport ext.c",
        vec![
            package(Root::Crate, &["a"], "a"),
            package(Root::Crate, &["b"], "b"),
            package(Root::External("ext"), &["c"], "c"),
        ],
    );
}

#[test]
fn each_import_statement_becomes_an_import_item_in_the_file() {
    let parsed = parse_source("import crate.a\nimport crate.b");

    assert_eq!(parsed.import_statements, 2);
}

#[test]
fn comments_between_imports_are_ignored() {
    assert_imports(
        "import crate.a // first\n/* second */\nimport crate.b",
        vec![
            package(Root::Crate, &["a"], "a"),
            package(Root::Crate, &["b"], "b"),
        ],
    );
}

// ---------- errors and recovery ----------

#[test]
fn bare_import_keyword_is_a_fault() {
    let parsed = parse_source("import");

    assert!(!parsed.faults.is_empty());
    assert!(parsed.imports.is_empty());
}

#[test]
fn import_crate_without_a_path_is_a_fault() {
    let parsed = parse_source("import crate");

    assert!(
        parsed
            .faults
            .iter()
            .any(|f| f.contains("invalid import path")),
        "{:?}",
        parsed.faults
    );
}

#[test]
fn import_starting_with_a_literal_is_a_fault() {
    let parsed = parse_source("import 1");

    assert!(
        parsed
            .faults
            .iter()
            .any(|f| f.contains("invalid in import")),
        "{:?}",
        parsed.faults
    );
    assert!(parsed.imports.is_empty());
}

#[test]
fn bad_import_does_not_stop_later_imports_from_parsing() {
    let parsed = parse_source("import 1\nimport crate.good");

    assert_eq!(parsed.faults.len(), 1, "{:?}", parsed.faults);
    assert_eq!(
        parsed.imports,
        vec![OwnedImp {
            root: OwnedRoot::Crate,
            segments: vec!["good".to_string()],
            target: OwnedTarget::Package("good".to_string()),
            alias: None,
        }]
    );
}

#[test]
fn unclosed_item_list_is_a_fault() {
    let parsed = parse_source("import crate.net.{a, b");

    assert!(!parsed.faults.is_empty());
}

#[test]
fn unclosed_multi_import_block_is_a_fault() {
    let parsed = parse_source("import (\n    crate.a\n");

    assert!(!parsed.faults.is_empty());
}
