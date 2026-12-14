//! `import` (GRAMMAR 2.1).
//!
//! The AST has one flat [`Import`] per imported path, so a group that nests packages is flattened:
//! `import crate.a{this, f, package.{name}}` gives `crate.a` with items `this, f` and `crate.a.package` with item
//! `name`.

use ast::{FaultKind, Import, ImportItem, ImportRoot, ImportTarget};
use tokenizer::token::{Ident, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::{collections::array::Arr, span::Span};

use crate::{
    AbortResult, HasCursor, Progress, Report, expect_ident, expected, fault_here, finish_statement,
    list,
};

/// `import path` or `import ( path ... )`, at the `import` keyword. Paths in the parenthesized form are
/// separated by newlines or `,`; a path that fails is skipped (its fault is recorded) and the others are kept.
pub fn import<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<Import>> {
    parser.cursor().bump(); // `import`

    let mut imports = vec![];
    if parser.cursor().at_symbol(Symbol::RoundOpen) {
        import_many(parser, &mut imports)?;
    } else {
        import_path(parser, &mut imports)?;
    }

    finish_statement(parser.cursor())?;
    Ok(imports)
}

fn import_many<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    imports: &mut Vec<Import>,
) -> AbortResult<()> {
    parser.cursor().bump(); // `(`
    let mut progress = Progress::new(parser.cursor());
    loop {
        let cursor = parser.cursor();
        while cursor.eat_symbol(Symbol::Comma) || cursor.eat_symbol(Symbol::SemiColon) {}

        if cursor.eat_symbol(Symbol::RoundClose) {
            return Ok(());
        }

        if cursor.at_endfile() {
            return Err(expected(cursor, Symbol::RoundClose.as_str()));
        }

        let start = cursor.position();
        let failed = match import_path(parser, imports) {
            Ok(()) => {
                let cursor = parser.cursor();
                let separated = cursor.at_symbol(Symbol::Comma)
                    || cursor.at_symbol(Symbol::RoundClose)
                    || cursor.endline_before()
                    || cursor.at_endfile();
                if !separated {
                    let _ = expected(cursor, "`,`, a newline or `)`");
                }
                !separated
            }
            Err(_) => true,
        };

        if failed {
            skip_to_next_path(parser, start);
        }

        progress.ensure(parser.cursor());
    }
}

/// After a broken path: skips to the `,`, the `)` or the next line. Always consumes a token when the broken
/// path consumed nothing, so the loop cannot stall.
fn skip_to_next_path<'source, 'sinks, P: HasCursor<'source, 'sinks>>(parser: &mut P, start: usize) {
    let cursor = parser.cursor();
    let at_stop = |cursor: &mut tokenizer::Cursor<'_, '_, ast::Fault>| {
        cursor.at_endfile() || cursor.at_symbol(Symbol::RoundClose)
    };

    if cursor.position() == start && !at_stop(cursor) {
        cursor.bump();
    }

    while !at_stop(cursor) && !cursor.at_symbol(Symbol::Comma) && !cursor.endline_before() {
        cursor.bump();
    }
}

/// `root segment_chain [as IDENT]`; pushes one import, plus one per nested package of a group.
fn import_path<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    imports: &mut Vec<Import>,
) -> AbortResult<()> {
    let cursor = parser.cursor();
    let start = cursor.span();
    let root = match cursor.kind().clone() {
        TokenKind::Keyword(Keyword::Crate) => {
            cursor.bump();
            ImportRoot::Crate
        }
        // the dot is the first separator of the chain: `.net`
        TokenKind::Symbol(Symbol::Dot) => ImportRoot::Local { up: 0 },
        TokenKind::Ident(name) => {
            cursor.bump();
            ImportRoot::External(name)
        }
        other => return Err(fault_here(cursor, FaultKind::InvalidInImport(other))),
    };

    import_chain(parser, root, vec![], start, imports)
}

/// The rest of a path after `segments`: `.name`, `.*`, `.this`, `.{group}`, `{group}`, `as alias`.
fn import_chain<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    root: ImportRoot,
    mut segments: Vec<Ident>,
    start: Span,
    imports: &mut Vec<Import>,
) -> AbortResult<()> {
    let mut nested = vec![];
    let target = loop {
        let cursor = parser.cursor();
        // the root `.` of `.net` may start a line (`import (` newline `.net`), a later `.` must not
        let leading = segments.is_empty() && matches!(root, ImportRoot::Local { .. });
        let dotted = cursor.at_symbol(Symbol::Dot) && (leading || !cursor.endline_before());

        if dotted {
            cursor.bump();
            match cursor.kind().clone() {
                TokenKind::Symbol(Symbol::Mul) => {
                    cursor.bump();
                    break ImportTarget::Glob;
                }
                TokenKind::Symbol(Symbol::CurlyOpen) => {
                    break import_items(parser, &root, &segments, &mut nested)?;
                }
                TokenKind::Keyword(Keyword::This) => {
                    cursor.bump();
                    break package_target(parser, &segments, start)?;
                }
                // a name, or the fault "expected an identifier" for a dangling dot
                _ => segments.push(expect_ident(cursor)?),
            }
        } else if !segments.is_empty()
            && !cursor.endline_before()
            && cursor.at_symbol(Symbol::CurlyOpen)
        {
            break import_items(parser, &root, &segments, &mut nested)?;
        } else {
            break package_target(parser, &segments, start)?;
        }
    };

    let cursor = parser.cursor();
    let alias = match target {
        ImportTarget::Package { .. } if !cursor.endline_before() && cursor.eat(&AS) => {
            Some(expect_ident(cursor)?)
        }
        _ => None,
    };

    let span = match cursor.prev_span() {
        Some(end) => start.combine(end),
        None => start,
    };

    // a group that only holds nested packages has nothing of its own to import
    let only_nested = matches!(&target, ImportTarget::Items { items, this } if items.is_empty() && !this)
        && !nested.is_empty();
    if !only_nested {
        imports.push(Import {
            root,
            segments: Arr::from_vec(segments),
            target,
            alias,
            span,
        });
    }

    imports.extend(nested);
    Ok(())
}

const AS: TokenKind = TokenKind::Keyword(Keyword::As);

/// A path without a group or `*` imports its last segment as a package.
fn package_target<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    segments: &[Ident],
    start: Span,
) -> AbortResult<ImportTarget> {
    match segments.last() {
        Some(name) => Ok(ImportTarget::Package { name: name.clone() }),
        None => {
            let span = match parser.cursor().prev_span() {
                Some(end) => start.combine(end),
                None => start,
            };
            Err(parser
                .cursor()
                .faults_mut()
                .error(FaultKind::InvalidImportPath, span))
        }
    }
}

/// `{ this, name [as alias], name.more.{...}, ... }` at the `{`. Items with a path of their own go to `nested`.
fn import_items<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    root: &ImportRoot,
    segments: &[Ident],
    nested: &mut Vec<Import>,
) -> AbortResult<ImportTarget> {
    if matches!(
        parser.cursor().nth(1).kind,
        TokenKind::Symbol(Symbol::CurlyClose)
    ) {
        return Err(fault_here(parser.cursor(), FaultKind::EmptyImportGroup));
    }

    let mut this = false;
    let mut items = vec![];
    list(parser, Symbol::CurlyOpen, Symbol::CurlyClose, |parser| {
        let cursor = parser.cursor();
        match cursor.kind().clone() {
            TokenKind::Keyword(Keyword::This) => {
                cursor.bump();
                if cursor.at(&AS) {
                    let unsupported = FaultKind::Unsupported("an alias on `this`".into());
                    return Err(fault_here(cursor, unsupported));
                }

                this = true;
                Ok(())
            }
            TokenKind::Ident(name) => {
                let start = cursor.span();
                cursor.bump();
                let has_path = !cursor.endline_before()
                    && (cursor.at_symbol(Symbol::Dot) || cursor.at_symbol(Symbol::CurlyOpen));
                if has_path {
                    let mut path = segments.to_vec();
                    path.push(name);
                    return parser
                        .nested(|parser| import_chain(parser, root.clone(), path, start, nested));
                }

                let alias = if cursor.eat(&AS) {
                    Some(expect_ident(cursor)?)
                } else {
                    None
                };
                items.push(ImportItem { name, alias });
                Ok(())
            }
            other => Err(fault_here(cursor, FaultKind::InvalidInImport(other))),
        }
    })?;

    Ok(ImportTarget::Items {
        items: Arr::from_vec(items),
        this,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasCursor;
    use crate::helpers::testing::{Run, run};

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
        } = run(source, |parser| import(parser));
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
        assert_eq!(ok("import crate.a;"), ["crate.a"]);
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
        let Run { result, .. } = run("import crate.a.b as c", |parser| import(parser));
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
}
