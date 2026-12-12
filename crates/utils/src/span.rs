use std::{fmt::Display, path::Path, sync::Arc};

use crate::{collections::id_arena::IdArena, impl_sol_ids};

impl_sol_ids!(FileId);

#[derive(Debug, Clone)]
pub struct SpanDisplayPath<'a> {
    pub span: Span,
    pub files: &'a IdArena<FileId, Arc<Path>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Span {
    pub path: FileId,
    pub start: SpanLine,
    pub end: SpanLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SpanLine {
    pub line: usize,
    pub offset: usize,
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

    pub fn combine(self, other: Self) -> Self {
        debug_assert_eq!(self.path, other.path);

        let start_line = self.start.line.min(other.start.line);
        let start_offset = self.combine_start_offset(&other);

        let end_line = self.end.line.max(other.end.line);
        let end_offset = self.combine_end_offset(&other);

        Self {
            path: self.path,
            start: SpanLine {
                line: start_line,
                offset: start_offset,
            },
            end: SpanLine {
                line: end_line,
                offset: end_offset,
            },
        }
    }

    pub fn display_with_span<'a>(
        &self,
        files: &'a IdArena<FileId, Arc<Path>>,
    ) -> SpanDisplayPath<'a> {
        SpanDisplayPath { span: *self, files }
    }

    fn combine_start_offset(&self, other: &Self) -> usize {
        if self.start.line == other.start.line {
            return self.start.offset.min(other.start.offset);
        }

        if self.start.line < other.start.line {
            self.start.offset
        } else {
            other.start.offset
        }
    }

    fn combine_end_offset(&self, other: &Self) -> usize {
        if self.end.line == other.end.line {
            return self.end.offset.max(other.end.offset);
        }

        if self.end.line > other.end.line {
            self.end.offset
        } else {
            other.end.offset
        }
    }
}
impl<'a> Display for SpanDisplayPath<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Ok(path) = self.files.get(self.span.path) {
            return format_args!("{}:{}", path.as_os_str().to_string_lossy(), self.span).fmt(f);
        }

        self.span.fmt(f)
    }
}

impl Display for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.path.is_error() {
            return "".fmt(f);
        }

        if self.start == self.end {
            return format_args!("{}:{}", self.start.line, self.start.offset).fmt(f);
        }

        if self.start.line == self.end.line {
            return format_args!(
                "{}:{} - {}",
                self.start.line, self.start.offset, self.end.offset
            )
            .fmt(f);
        }

        format_args!(
            "{}:{} - {}:{}",
            self.start.line, self.start.offset, self.end.line, self.end.offset
        )
        .fmt(f)
    }
}
