//! Showing a fault: the preview comes from the [`SourceMap`], never from the disk.

use crate::{
    fault::{Backtrace, DisplayErrorMode, FaultMode, Faultable},
    span::{SourceMap, Span, SpanLine},
};

struct Fault {
    kind: String,
    span: Span,
    mode: FaultMode,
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

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }

    fn new_fault(kind: String, span: Span, mode: FaultMode) -> Self {
        Self {
            kind,
            span,
            mode,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}

fn at(line: usize, from: usize, to: usize, file: crate::span::FileId) -> Fault {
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
