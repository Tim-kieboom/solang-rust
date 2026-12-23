use crate::span::{FileId, SourceMap, Span, SpanLine};

fn file() -> (SourceMap, FileId) {
    let mut files = SourceMap::new();
    let id = files.insert("src/main.mol");
    (files, id)
}

#[test]
fn every_inserted_file_gets_its_own_id() {
    let mut files = SourceMap::new();
    let a = files.insert("a/main.sol");
    let b = files.insert("b/main.sol");

    assert_ne!(a, b);
    assert!(!a.is_error() && !b.is_error());
    assert!(files.get(b).is_ok_and(|path| path.ends_with("b/main.sol")));
}

fn span(path: FileId, start: (usize, usize), end: (usize, usize)) -> Span {
    Span {
        path,
        start: SpanLine {
            line: start.0,
            offset: start.1,
        },
        end: SpanLine {
            line: end.0,
            offset: end.1,
        },
    }
}

// ---------- constructors ----------

#[test]
fn new_error_is_an_empty_span_at_the_error_file() {
    let span = Span::new_error();

    assert!(span.path.is_error());
    assert_eq!(span.start, SpanLine { line: 0, offset: 0 });
    assert_eq!(span.start, span.end);
}

#[test]
fn new_line_starts_and_ends_at_the_same_position() {
    let (_, id) = file();
    let at = SpanLine { line: 3, offset: 7 };

    let span = Span::new_line(id, at);

    assert_eq!(span.path, id);
    assert_eq!(span.start, at);
    assert_eq!(span.end, at);
}

// ---------- combine ----------

#[test]
fn combine_same_line_covers_both_offsets() {
    let (_, id) = file();

    let combined = span(id, (1, 2), (1, 5)).combine(span(id, (1, 8), (1, 10)));

    assert_eq!(combined, span(id, (1, 2), (1, 10)));
}

#[test]
fn combine_is_symmetric() {
    let (_, id) = file();
    let a = span(id, (1, 2), (1, 5));
    let b = span(id, (4, 1), (6, 3));

    assert_eq!(a.combine(b), b.combine(a));
}

#[test]
fn combine_across_lines_takes_earliest_start_and_latest_end() {
    let (_, id) = file();

    let combined = span(id, (2, 9), (2, 12)).combine(span(id, (5, 1), (6, 4)));

    assert_eq!(combined, span(id, (2, 9), (6, 4)));
}

#[test]
fn combine_start_offset_comes_from_the_earlier_line_not_the_smaller_offset() {
    let (_, id) = file();

    // line 1 offset 20 starts before line 2 offset 0
    let combined = span(id, (1, 20), (1, 22)).combine(span(id, (2, 0), (2, 3)));

    assert_eq!(
        combined.start,
        SpanLine {
            line: 1,
            offset: 20
        }
    );
    assert_eq!(combined.end, SpanLine { line: 2, offset: 3 });
}

#[test]
fn combine_end_offset_comes_from_the_later_line_not_the_larger_offset() {
    let (_, id) = file();

    // line 3 offset 1 ends after line 2 offset 40
    let combined = span(id, (1, 0), (2, 40)).combine(span(id, (3, 0), (3, 1)));

    assert_eq!(combined.end, SpanLine { line: 3, offset: 1 });
}

#[test]
fn combine_with_itself_is_unchanged() {
    let (_, id) = file();
    let a = span(id, (2, 3), (4, 5));

    assert_eq!(a.combine(a), a);
}

#[test]
fn combine_nested_span_keeps_the_outer_one() {
    let (_, id) = file();
    let outer = span(id, (1, 0), (9, 9));
    let inner = span(id, (3, 4), (5, 6));

    assert_eq!(outer.combine(inner), outer);
}

// ---------- display ----------

#[test]
fn display_error_file_is_empty() {
    assert_eq!(Span::new_error().to_string(), "");
}

#[test]
fn display_single_position() {
    let (_, id) = file();

    assert_eq!(span(id, (3, 7), (3, 7)).to_string(), "3:7");
}

#[test]
fn display_range_on_one_line() {
    let (_, id) = file();

    assert_eq!(span(id, (3, 7), (3, 12)).to_string(), "3:7 - 12");
}

#[test]
fn display_range_over_several_lines() {
    let (_, id) = file();

    assert_eq!(span(id, (3, 7), (5, 2)).to_string(), "3:7 - 5:2");
}

#[test]
fn display_with_span_prefixes_the_file_path() {
    let (files, id) = file();

    let shown = span(id, (3, 7), (3, 12))
        .display_with_span(&files)
        .to_string();

    assert_eq!(shown, "src/main.mol:3:7 - 12");
}

#[test]
fn display_with_span_falls_back_to_the_span_for_an_unknown_file() {
    let (files, _) = file();

    let shown = span(FileId::ERROR, (3, 7), (3, 7))
        .display_with_span(&files)
        .to_string();

    // the error file is not in the arena, and the error span prints nothing
    assert_eq!(shown, "");
}
