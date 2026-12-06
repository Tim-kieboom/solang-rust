use std::fmt::Display;

use crate::impl_sol_ids;

impl_sol_ids!(FileId);
impl_sol_ids!(PackageId);

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Span {
    pub path: FileId,
    pub start: SpanLine,
    pub end: SpanLine,
}

impl Span {
    pub fn new_error() -> Self {
        let line = SpanLine { line: 0, offset: 0 };
        Self {
            path: FileId::ERROR,
            start: line,
            end: line,
        }
    }

    pub fn new_line(path: FileId, line: SpanLine) -> Self {
        Self {
            path,
            start: line,
            end: line,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SpanLine {
    pub line: usize,
    pub offset: usize,
}

impl Display for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.start == self.end {
            return format_args!("{}:{}", self.start.line, self.start.offset).fmt(f);
        }

        if self.start.line == self.end.line {
            return format_args!(
                "{}:{}-{}",
                self.start.line, self.start.offset, self.end.offset
            )
            .fmt(f);
        }

        format_args!(
            "{}:{}-{}:{}",
            self.start.line, self.start.offset, self.end.line, self.end.offset
        )
        .fmt(f)
    }
}
