//! Showing a fault: the preview comes from the [`SourceMap`], never from the disk.

use crate::{Backtrace, Details, DisplayErrorMode, FaultMode, Faultable, Fix, FixSafety};
use utils::span::{SourceMap, Span, SpanLine};

struct Fault {
    kind: String,
    span: Span,
    mode: FaultMode,
    details: Details,
    #[cfg(debug_assertions)]
    backtrace: Backtrace,
}

impl Faultable<String> for Fault {
    fn kind(&self) -> &String {
        &self.kind
    }

    fn span(&self) -> &Span {
        &self.span
    }

    fn mode(&self) -> &FaultMode {
        &self.mode
    }

    fn name(&self) -> &'static str {
        "Bad"
    }

    fn details(&self) -> &Details {
        &self.details
    }

    fn details_mut(&mut self) -> &mut Details {
        &mut self.details
    }

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }

    fn new_fault(kind: String, span: Span, mode: FaultMode) -> Self {
        Self {
            kind,
            span,
            mode,
            details: Details::default(),
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}

fn at(line: usize, from: usize, to: usize, file: utils::span::FileId) -> Fault {
    let span = Span {
        path: file,
        start: SpanLine { line, offset: from },
        end: SpanLine { line, offset: to },
    };
    Fault::new_error("bad".to_string(), span)
}

const PREVIEW: DisplayErrorMode = DisplayErrorMode::NONE.add(DisplayErrorMode::WITH_PREVIEW);

#[test]
fn the_preview_shows_the_text_the_source_map_holds_for_a_file_that_is_not_on_the_disk() {
    let mut files = SourceMap::new();
    let id = files.insert_with_text("<memory>/never/on/disk.sol", b"first\nsecond line\nthird\n");

    let shown = at(2, 1, 7, id).to_display(&files, PREVIEW).to_string();

    assert!(shown.contains("second line"), "{shown}");
    assert!(shown.contains("bad"), "{shown}");
}

#[test]
fn a_file_without_text_is_shown_without_a_preview_and_does_not_panic() {
    let mut files = SourceMap::new();
    let id = files.insert("<memory>/no/text.sol");

    let shown = at(2, 1, 7, id).to_display(&files, PREVIEW).to_string();

    assert!(
        shown.contains("bad") && shown.contains("no/text.sol"),
        "{shown}"
    );
    assert!(!shown.contains('│'), "{shown}");
}

/// Where the carets of each caret line are: (the column of the first one, how many), counted from the start of
/// the source line that sits right of the `│`.
fn carets_of(shown: &str) -> Vec<(usize, usize)> {
    shown
        .lines()
        .filter(|line| line.contains('^'))
        .map(|line| {
            let text = line.split_once("│ ").expect("a preview line").1;
            let first = text.find('^').expect("a caret");
            (first, text.matches('^').count())
        })
        .collect()
}

fn preview(source: &str, span: Span, files: &mut SourceMap) -> String {
    let id = files.insert_with_text("<memory>/carets.sol", source.as_bytes());
    let span = Span { path: id, ..span };
    Fault::new_error("bad".to_string(), span)
        .to_display(files, PREVIEW)
        .to_string()
}

fn span_of(from: (usize, usize), to: (usize, usize)) -> Span {
    Span {
        path: utils::span::FileId::ERROR,
        start: SpanLine {
            line: from.0,
            offset: from.1,
        },
        end: SpanLine {
            line: to.0,
            offset: to.1,
        },
    }
}

#[test]
fn the_carets_sit_under_the_token_the_span_names() {
    let mut files = SourceMap::new();
    let source = "main() {\n    x := )\n}\n";

    // the `)` is the tenth character of its line: offsets count from 0
    let shown = preview(source, span_of((2, 9), (2, 10)), &mut files);

    assert_eq!(carets_of(&shown), [(9, 1)], "{shown}");
}

#[test]
fn a_token_at_the_start_of_a_line_gets_a_caret() {
    let mut files = SourceMap::new();

    let shown = preview(")\n", span_of((1, 0), (1, 1)), &mut files);

    assert_eq!(carets_of(&shown), [(0, 1)], "{shown}");
}

#[test]
fn a_longer_token_gets_one_caret_per_character() {
    let mut files = SourceMap::new();

    let shown = preview("let abc = 1\n", span_of((1, 4), (1, 7)), &mut files);

    assert_eq!(carets_of(&shown), [(4, 3)], "{shown}");
}

#[test]
fn a_span_over_several_lines_marks_the_rest_of_the_first_the_whole_middle_and_the_start_of_the_last()
 {
    let mut files = SourceMap::new();
    let source = "a := f(\n    one,\n    two)\n";

    let shown = preview(source, span_of((1, 5), (3, 7)), &mut files);

    // `f(` to the end of line 1, all of line 2, `    two` up to the end of the span on line 3
    assert_eq!(carets_of(&shown), [(5, 2), (0, 8), (0, 7)], "{shown}");
}

fn line_span(file: utils::span::FileId, line: usize, from: usize, to: usize) -> Span {
    Span {
        path: file,
        start: SpanLine { line, offset: from },
        end: SpanLine { line, offset: to },
    }
}

#[test]
fn a_fault_shows_its_name_its_places_in_source_order_and_its_notes_and_fixes() {
    let mut files = SourceMap::new();
    let id = files.insert_with_text("src/main.sol", b"a := 1\n\nb := a + true\n");

    let shown = at(3, 9, 13, id)
        .with_primary("this is a `bool`")
        .with_label(line_span(id, 1, 0, 1), "`a` is an `int`")
        .with_label(line_span(id, 3, 5, 6), "used here")
        .with_note("`+` takes two numbers")
        .with_fix(Fix {
            span: line_span(id, 3, 9, 13),
            replacement: "1".into(),
            message: "add a number".into(),
            safety: FixSafety::Suggested,
        })
        .to_display(&files, PREVIEW)
        .to_string();

    let expected = "\
Error[Bad] at src/main.sol:3:10 - 14:
bad
  1.│ a := 1
    │ - `a` is an `int`
  2.│ 
  3.│ b := a + true
    │      - used here
    │          ^^^^ this is a `bool`
    └───────────────
  = note: `+` takes two numbers
  = help: add a number: `1` (suggested)
";
    assert_eq!(shown, expected);
}

#[test]
fn a_place_in_another_file_comes_after_the_primary_one_under_its_own_path() {
    let mut files = SourceMap::new();
    let first = files.insert_with_text("src/a.sol", b"one\n");
    let second = files.insert_with_text("src/b.sol", b"x\nx\nx\nx\nx\nx\nx\nx\nx\nsecond\n");

    let shown = at(10, 0, 6, second)
        .with_label(line_span(first, 1, 0, 3), "defined here")
        .to_display(&files, PREVIEW)
        .to_string();

    let expected = "\
Error[Bad] at src/b.sol:10:1 - 7:
bad
   9.│ x
  10.│ second
     │ ^^^^^^
     ├─ at src/a.sol:1:1 - 4
   1.│ one
     │ --- defined here
     └────────
";
    assert_eq!(shown, expected);
}

#[test]
fn without_a_preview_the_other_places_are_still_named() {
    let mut files = SourceMap::new();
    let id = files.insert_with_text("src/main.sol", b"ab\ncd\n");

    let shown = at(2, 0, 2, id)
        .with_label(line_span(id, 1, 0, 2), "first here")
        .to_display(&files, DisplayErrorMode::NONE)
        .to_string();

    let expected = "\
Error[Bad] at src/main.sol:2:1 - 3:
bad
at src/main.sol:1:1 - 3: first here
";
    assert_eq!(shown, expected);
}

#[test]
fn lines_that_are_left_out_between_two_places_are_marked() {
    let mut files = SourceMap::new();
    let id = files.insert_with_text("src/main.sol", b"a\nb\nc\nd\ne\nf\ng\nh\ni\n");

    let shown = at(8, 0, 1, id)
        .with_label(line_span(id, 1, 0, 1), "first here")
        .to_display(&files, PREVIEW)
        .to_string();

    let expected = "\
Error[Bad] at src/main.sol:8:1 - 2:
bad
  1.│ a
    │ - first here
  2.│ b
    ┆
  7.│ g
  8.│ h
    │ ^
  9.│ i
    └───
";
    assert_eq!(shown, expected);
}
