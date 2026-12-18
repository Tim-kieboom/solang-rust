use crate::HasCursor;
use crate::item::import::*;
use crate::tests::{Run, run};
use ast::{Import, ImportRoot, ImportTarget};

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
    faults: Vec<String>,
    left: String,
}

fn parse(source: &str) -> Outcome {
    let Run {
        result,
        faults,
        left,
    } = run(source, |parser| {
        let mut imports = vec![];
        import(parser, &mut imports).map(|_| imports)
    });
    Outcome {
        failed: result.is_err(),
        imports: result.unwrap_or_default().iter().map(show).collect(),
        faults: faults.iter().map(|fault| fault.kind.to_string()).collect(),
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

fn fails(source: &str, needle: &str) {
    let outcome = parse(source);
    assert!(outcome.failed, "{source}: {:?}", outcome.imports);
    assert!(
        outcome.faults.iter().any(|fault| fault.contains(needle)),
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
    fails("import", "invalid in import");
    fails("import crate", "invalid import path");
    fails("import ext", "invalid import path");
    fails("import crate.", "expected ident");
    fails("import crate.a.", "expected ident");
    fails("import crate.a.{}", "empty");
    fails("import crate.this", "invalid import path");
    fails("import 1", "invalid in import");
    fails("import crate.a b", "newline or `;`");
    fails("import crate.a.{x", "expected");
    fails("import (crate.a", "expected");
}

#[test]
fn a_bad_group_item_is_skipped_and_the_rest_kept() {
    let outcome = parse("import crate.a.{this as x, y}");
    assert_eq!(outcome.imports, ["crate.a.{y}"]);
    assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
    assert!(outcome.faults[0].contains("alias on `this`"));

    let outcome = parse("import crate.a.{1, y}");
    assert_eq!(outcome.imports, ["crate.a.{y}"]);
    assert_eq!(outcome.faults.len(), 1);
}

#[test]
fn a_bad_path_in_parentheses_does_not_lose_the_others() {
    let outcome = parse("import (\n crate.a\n crate.\n crate.b\n)");
    assert_eq!(outcome.imports, ["crate.a", "crate.b"]);
    assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
    assert!(!outcome.failed);
    assert_eq!(outcome.left, "");

    let outcome = parse("import (crate.a, 1, crate.b)");
    assert_eq!(outcome.imports, ["crate.a", "crate.b"]);
    assert_eq!(outcome.faults.len(), 1);

    let outcome = parse("import (crate.a crate.b)");
    assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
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
    assert!(
        outcome
            .faults
            .iter()
            .any(|fault| fault.contains("nested too deeply"))
    );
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
