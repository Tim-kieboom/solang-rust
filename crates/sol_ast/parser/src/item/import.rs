//! `import` (GRAMMAR 2.1).
//!
//! The AST has one flat [`Import`] per imported path, so a group that nests packages is flattened:
//! `import crate.a{this, f, package.{name}}` gives `crate.a` with items `this, f` and `crate.a.package` with item
//! `name`.

use ast::{Import, ImportItem, ImportRoot, ImportTarget, StatementTag, Visibility};
use tokenizer::token::{Ident, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::{collections::array::Arr, span::Span};

use crate::{
    AbortResult, FaultKind, HasCursor, Progress, expect_ident, expected, fault_at, fault_here,
    finish_statement, item::declaration::modifiers, list, visibility,
};

const AS: TokenKind = TokenKind::Keyword(Keyword::As);

/// `[vis] import path` or `[vis] import ( path ... )`, at the visibility or the `import` keyword. The visibility
/// is the one of every path of the statement. Paths in the parenthesized form are
/// separated by newlines or `,`; a path that fails is skipped (its fault is recorded) and the others are kept.
pub(crate) fn import<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    imports: &mut Vec<Import>,
) -> AbortResult {
    let visibility = visibility(parser.cursor())?;
    modifiers(parser.cursor(), StatementTag::Import);
    let first_new = imports.len();
    parser.cursor().bump_keyword(Keyword::Import);

    let result = if parser.cursor().at_symbol(Symbol::RoundOpen) {
        import_many(parser, imports)
    } else {
        import_path(parser, imports)
    };

    // the paths that were read before a fault keep the visibility too
    for import in &mut imports[first_new..] {
        import.visibility = visibility;
    }

    result?;
    finish_statement(parser.cursor())?;
    Ok(())
}

fn import_many<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    imports: &mut Vec<Import>,
) -> AbortResult<()> {
    parser.cursor().bump_symbol(Symbol::RoundOpen);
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
    let at_stop = |cursor: &mut tokenizer::Cursor<'_, '_, crate::Fault>| {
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
        other => {
            return Err(fault_here(
                cursor,
                FaultKind::InvalidInImport(other.to_string().into()),
            ));
        }
    };

    import_chain(parser, root, vec![], start, imports)
}

/// The dotted path after the root: names, then `.*`, `.this`, a `{ group }` or nothing (a package).
/// Nested packages of a group go to `nested`.
fn import_target<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    root: &ImportRoot,
    segments: &mut Vec<Ident>,
    start: Span,
    nested: &mut Vec<Import>,
) -> AbortResult<ImportTarget> {
    loop {
        let cursor = parser.cursor();
        // the root `.` of `.net` may start a line (`import (` newline `.net`), a later `.` must not
        let leading = segments.is_empty() && matches!(root, ImportRoot::Local { .. });
        let dotted = cursor.at_symbol(Symbol::Dot) && (leading || !cursor.endline_before());
        if !dotted {
            let group_follows = !segments.is_empty()
                && !cursor.endline_before()
                && cursor.at_symbol(Symbol::CurlyOpen);
            if group_follows {
                return import_items(parser, root, segments, nested);
            }

            return package_target(parser, segments, start);
        }

        cursor.bump();
        match cursor.kind().clone() {
            TokenKind::Symbol(Symbol::Mul) => {
                cursor.bump();
                return Ok(ImportTarget::Glob);
            }
            TokenKind::Symbol(Symbol::CurlyOpen) => {
                return import_items(parser, root, segments, nested);
            }
            TokenKind::Keyword(Keyword::This) => {
                cursor.bump();
                return package_target(parser, segments, start);
            }
            // a name, or the fault "expected an identifier" for a dangling dot
            _ => segments.push(expect_ident(cursor)?),
        }
    }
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
    let target = import_target(parser, &root, &mut segments, start, &mut nested)?;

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
            attributes: Arr::new(),
            visibility: Visibility::Private,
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
            Err(fault_at(
                parser.cursor(),
                FaultKind::InvalidImportPath,
                span,
            ))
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

    let mut group = ImportGroup::default();
    list(parser, Symbol::CurlyOpen, Symbol::CurlyClose, |parser| {
        group_item(parser, root, segments, nested, &mut group)
    })?;

    Ok(ImportTarget::Items {
        items: Arr::from_vec(group.items),
        this: group.this,
    })
}

/// What the plain entries of a `{ group }` add up to.
#[derive(Default)]
struct ImportGroup {
    this: bool,
    items: Vec<ImportItem>,
}

/// One entry of a group: `this`, a name with an optional alias, or a name with a path of its own.
fn group_item<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    root: &ImportRoot,
    segments: &[Ident],
    nested: &mut Vec<Import>,
    group: &mut ImportGroup,
) -> AbortResult<()> {
    let cursor = parser.cursor();
    match cursor.kind().clone() {
        TokenKind::Keyword(Keyword::This) => {
            cursor.bump();
            if cursor.at(&AS) {
                let unsupported = FaultKind::Unsupported("an alias on `this`".into());
                return Err(fault_here(cursor, unsupported));
            }

            group.this = true;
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
            group.items.push(ImportItem { name, alias });
            Ok(())
        }
        other => Err(fault_here(
            cursor,
            FaultKind::InvalidInImport(other.to_string().into()),
        )),
    }
}
