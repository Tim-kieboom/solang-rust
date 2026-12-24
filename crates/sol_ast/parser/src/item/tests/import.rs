use crate::FaultTag;
use crate::HasCursor;
use crate::item::import::*;
use crate::support::Abort;
use crate::tests::{Run, run, word_after_visibility};
use ast::{Import, ImportRoot, ImportTarget, Visibility};

/// `crate.a.b`, `.net.*`, `ext.a.{this, x as y}`, ` as alias`: one import in a compact form.
fn show(import: &Import) -> String {
    let mut out = match &import.root {
        ImportRoot::Crate => "crate".to_string(),
        ImportRoot::Local { .. } => String::new(),
        ImportRoot::External(name) => name.as_str().to_string(),
    };
    for segment in import.segments.iter() {
        out += ".";
        out += segment.as_str();
    }

    match &import.target {
        ImportTarget::Package { .. } => {}
        ImportTarget::Glob => out += ".*",
        ImportTarget::Items { items, this } => {
            let mut names = vec![];
            if *this {
                names.push("this".to_string());
            }
            for item in items.iter() {
                names.push(match &item.alias {
                    Some(alias) => format!("{} as {}", item.name.as_str(), alias.as_str()),
                    None => item.name.as_str().to_string(),
                });
            }
            out += &format!(".{{{}}}", names.join(", "));
        }
    }

    if let Some(alias) = &import.alias {
        out += &format!(" as {}", alias.as_str());
    }
    out
}

struct Outcome {
    imports: Vec<String>,
    failed: bool,
    faults: Vec<FaultTag>,
    left: String,
}

fn parse(source: &str) -> Outcome {
    let Run {
        result,
        faults,
        left,
    } = run(source, |parser| {
        let mut imports = vec![];
        if word_after_visibility(source) != "import" {
            return Err(Abort);
        }
        import(parser, &mut imports).map(|_| imports)
    });
    Outcome {
        failed: result.is_err(),
        imports: result.unwrap_or_default().iter().map(show).collect(),
        faults: faults.iter().map(|fault| fault.kind.tag()).collect(),
        left,
    }
}

fn ok(source: &str) -> Vec<String> {
    let outcome = parse(source);
    assert!(
        !outcome.failed && outcome.faults.is_empty(),
        "{source}: {:?}",
        outcome.faults
    );
    assert_eq!(outcome.left, "", "{source}");
    outcome.imports
}

fn fails(source: &str, kind: FaultTag) {
    let outcome = parse(source);
    assert!(outcome.failed, "{source}: {:?}", outcome.imports);
    assert!(
        outcome.faults.contains(&kind),
        "{source}: {:?}",
        outcome.faults
    );
}

#[test]
fn single_paths() {
    assert_eq!(ok("import crate.a"), ["crate.a"]);
    assert_eq!(ok("import crate.a.b"), ["crate.a.b"]);
    assert_eq!(ok("import .net"), [".net"]);
    assert_eq!(ok("import .net.http"), [".net.http"]);
    assert_eq!(ok("import ext.net"), ["ext.net"]);
    assert_eq!(ok("import crate.a as b"), ["crate.a as b"]);
    assert_eq!(ok("import crate.a.this"), ["crate.a"]);
    assert_eq!(ok("import crate.a.*"), ["crate.a.*"]);
}

#[test]
fn groups() {
    assert_eq!(ok("import crate.a.{x, y as z}"), ["crate.a.{x, y as z}"]);
    assert_eq!(ok("import crate.a.{this, x}"), ["crate.a.{this, x}"]);
    assert_eq!(ok("import crate.a.{this}"), ["crate.a.{this}"]);
    assert_eq!(ok("import crate.a{x, y}"), ["crate.a.{x, y}"]);
    assert_eq!(ok("import crate.a.{x, y,}"), ["crate.a.{x, y}"]);
    assert_eq!(ok("import crate.a.{\n x,\n y,\n}"), ["crate.a.{x, y}"]);
    assert_eq!(ok("import .net.{x}"), [".net.{x}"]);
    assert_eq!(ok("import ext.{x}"), ["ext.{x}"]);
}

#[test]
fn nested_groups_are_flattened() {
    assert_eq!(
        ok("import crate.a{this, function, package.{name}}"),
        ["crate.a.{this, function}", "crate.a.package.{name}"]
    );
    assert_eq!(
        ok("import crate.a.{b.{c, d}, e}"),
        ["crate.a.{e}", "crate.a.b.{c, d}"]
    );
    // a group with only nested packages has nothing of its own
    assert_eq!(ok("import crate.a.{b.{c}}"), ["crate.a.b.{c}"]);
    assert_eq!(ok("import crate.a.{b.c}"), ["crate.a.b.c"]);
    assert_eq!(ok("import crate.a.{b.c as d}"), ["crate.a.b.c as d"]);
    assert_eq!(ok("import crate.a.{b.*}"), ["crate.a.b.*"]);
    assert_eq!(ok("import crate.a.{b.{c.{d}}}"), ["crate.a.b.c.{d}"]);
}

#[test]
fn many_paths_in_parentheses() {
    assert_eq!(
        ok("import (\n crate.a\n crate.b.{c, d}\n)"),
        ["crate.a", "crate.b.{c, d}"]
    );
    assert_eq!(ok("import (crate.a, crate.b)"), ["crate.a", "crate.b"]);
    assert_eq!(ok("import (crate.a, crate.b,)"), ["crate.a", "crate.b"]);
    assert_eq!(ok("import (\n .net\n .io\n)"), [".net", ".io"]);
    assert_eq!(ok("import ()"), Vec::<String>::new());
    assert_eq!(
        ok("import (\n crate.a as b\n ext.c\n)"),
        ["crate.a as b", "ext.c"]
    );
}

#[test]
fn a_new_line_ends_the_path() {
    let outcome = parse("import crate.a\n.b");
    assert_eq!(outcome.imports, ["crate.a"]);
    assert_eq!(outcome.left, ". b");
    assert!(outcome.faults.is_empty());
}

#[test]
fn errors() {
    fails("import", FaultTag::InvalidInImport);
    fails("import crate", FaultTag::InvalidImportPath);
    fails("import ext", FaultTag::InvalidImportPath);
    fails("import crate.", FaultTag::ExpectedIdent);
    fails("import crate.a.", FaultTag::ExpectedIdent);
    fails("import crate.a.{}", FaultTag::EmptyImportGroup);
    fails("import crate.this", FaultTag::InvalidImportPath);
    fails("import 1", FaultTag::InvalidInImport);
    fails("import crate.a b", FaultTag::ExpectedStatementEnd);
    fails("import crate.a.{x", FaultTag::ExpectedExactToken);
    fails("import (crate.a", FaultTag::ExpectedExactToken);
}

#[test]
fn a_bad_group_item_is_skipped_and_the_rest_kept() {
    let outcome = parse("import crate.a.{this as x, y}");
    assert_eq!(outcome.imports, ["crate.a.{y}"]);
    assert_eq!(
        outcome.faults,
        [FaultTag::Unsupported],
        "{:?}",
        outcome.faults
    );
    assert!(outcome.faults[0] == FaultTag::Unsupported);

    let outcome = parse("import crate.a.{1, y}");
    assert_eq!(outcome.imports, ["crate.a.{y}"]);
    assert_eq!(outcome.faults, [FaultTag::InvalidInImport]);
}

#[test]
fn a_bad_path_in_parentheses_does_not_lose_the_others() {
    let outcome = parse("import (\n crate.a\n crate.\n crate.b\n)");
    assert_eq!(outcome.imports, ["crate.a", "crate.b"]);
    assert_eq!(
        outcome.faults,
        [FaultTag::ReservedKeyword],
        "{:?}",
        outcome.faults
    );
    assert!(!outcome.failed);
    assert_eq!(outcome.left, "");

    let outcome = parse("import (crate.a, 1, crate.b)");
    assert_eq!(outcome.imports, ["crate.a", "crate.b"]);
    assert_eq!(outcome.faults, [FaultTag::InvalidInImport]);

    let outcome = parse("import (crate.a crate.b)");
    assert_eq!(
        outcome.faults,
        [FaultTag::ExpectedExactToken],
        "{:?}",
        outcome.faults
    );
    assert_eq!(outcome.imports, ["crate.a"]);
}

#[test]
fn import_stops_before_the_next_line() {
    let outcome = parse("import crate.a\nf() {}");
    assert_eq!(outcome.imports, ["crate.a"]);
    assert_eq!(outcome.left, "f ( ) { }");
}

#[test]
fn spans_cover_the_path() {
    let Run { result, .. } = run("import crate.a.b as c", |parser| {
        let mut imports = vec![];
        import(parser, &mut imports).map(|_| imports)
    });
    let imports = result.unwrap_or_default();
    assert_eq!(imports.len(), 1);
    let span = imports[0].span;
    let start = run("import crate.a.b as c", |parser| {
        parser.cursor().bump();
        parser.cursor().span()
    })
    .result;
    assert_eq!(span.start, start.start);
    assert_eq!(span.end.line, start.start.line);
    assert_eq!(span.end.offset, start.start.offset + "crate.a.b as c".len());
}

#[test]
fn deep_nesting_is_a_fault_not_a_stack_overflow() {
    let source = format!("import crate.a{}x{}", ".{b".repeat(3000), "}".repeat(3000));
    let outcome = parse(&source);
    assert!(outcome.faults.contains(&FaultTag::NestedTooDeeply));
}

#[test]
fn every_prefix_terminates() {
    let source = "import (\n crate.a{this, f, package.{name as n}}\n .net.*\n ext.x as y,\n)\n";
    for end in 0..=source.len() {
        let _ = parse(&source[..end]);
    }

    for source in [
        "import (",
        "import )",
        "import {",
        "import ( ( (",
        "import crate.a.{{{{",
        "import . . .",
        "import (,,,)",
    ] {
        let _ = parse(source);
    }
}

/// The visibility of every import that `source` gives, with the compact form of its path.
fn visibilities(source: &str) -> Vec<(Visibility, String)> {
    let Run { result, .. } = run(source, |parser| {
        let mut imports = vec![];
        import(parser, &mut imports).map(|_| imports)
    });
    let imports = result.expect("the import parses");
    imports
        .iter()
        .map(|import| (import.visibility, show(import)))
        .collect()
}

#[test]
fn an_import_is_private_without_a_visibility() {
    assert_eq!(
        visibilities("import crate.a"),
        [(Visibility::Private, "crate.a".to_string())]
    );
}

#[test]
fn an_import_takes_every_visibility() {
    let cases = [
        ("pub import crate.a", Visibility::Pub),
        ("pub(crate) import crate.a", Visibility::PubCrate),
        ("pub(this) import crate.a", Visibility::PubThis),
        ("pub ( crate ) import crate.a", Visibility::PubCrate),
    ];

    for (source, expected) in cases {
        assert_eq!(
            visibilities(source),
            [(expected, "crate.a".to_string())],
            "{source}"
        );
    }
}

#[test]
fn a_public_import_keeps_its_path_and_alias() {
    assert_eq!(
        visibilities("pub import .net"),
        [(Visibility::Pub, ".net".to_string())]
    );
    assert_eq!(
        visibilities("pub import crate.a as b"),
        [(Visibility::Pub, "crate.a as b".to_string())]
    );
    assert_eq!(
        visibilities("pub(crate) import crate.a.*"),
        [(Visibility::PubCrate, "crate.a.*".to_string())]
    );
}

#[test]
fn the_visibility_of_a_group_goes_to_every_flattened_path() {
    assert_eq!(
        visibilities("pub(this) import crate.a.{x, b.{c, d}}"),
        [
            (Visibility::PubThis, "crate.a.{x}".to_string()),
            (Visibility::PubThis, "crate.a.b.{c, d}".to_string()),
        ]
    );
}

#[test]
fn the_visibility_of_a_parenthesized_import_goes_to_every_path() {
    assert_eq!(
        visibilities("pub import (\n crate.a\n .net\n crate.b.{c}\n)"),
        [
            (Visibility::Pub, "crate.a".to_string()),
            (Visibility::Pub, ".net".to_string()),
            (Visibility::Pub, "crate.b.{c}".to_string()),
        ]
    );
}

#[test]
fn the_visibility_does_not_leak_into_the_imports_before_it() {
    let Run { result, .. } = run("pub import crate.b", |parser| {
        let mut imports = vec![];
        import(parser, &mut imports)?;
        Ok::<_, crate::Abort>(imports)
    });
    assert_eq!(result.expect("parses")[0].visibility, Visibility::Pub);

    let Run { result, .. } = run("import crate.b", |parser| {
        let mut imports = vec![];
        let before = ast::Import {
            attributes: utils::collections::array::Arr::new(),
            visibility: Visibility::Pub,
            root: ImportRoot::Crate,
            segments: utils::collections::array::Arr::new(),
            target: ImportTarget::Glob,
            alias: None,
            span: utils::span::Span::new_error(),
        };
        imports.push(before);
        import(parser, &mut imports)?;
        Ok::<_, crate::Abort>(imports)
    });
    let imports = result.expect("parses");
    assert_eq!(imports[0].visibility, Visibility::Pub, "untouched");
    assert_eq!(imports[1].visibility, Visibility::Private);
}

#[test]
fn a_visibility_without_a_path_is_a_fault() {
    fails("pub import", FaultTag::InvalidInImport);
    fails("pub(crate) import crate.", FaultTag::ExpectedIdent);
    fails("pub(crate import crate.a", FaultTag::ExpectedExactToken);
}

#[test]
fn a_path_that_fails_in_a_public_group_keeps_the_good_ones_public() {
    let Run { result, .. } = run("pub import (\n crate.a\n crate.\n crate.b\n)", |parser| {
        let mut imports = vec![];
        let outcome = import(parser, &mut imports);
        (outcome.is_ok(), imports)
    });
    let (_, imports) = result;
    assert_eq!(
        imports
            .iter()
            .map(|import| (import.visibility, show(import)))
            .collect::<Vec<_>>(),
        [
            (Visibility::Pub, "crate.a".to_string()),
            (Visibility::Pub, "crate.b".to_string()),
        ]
    );
}
