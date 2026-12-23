use std::{fmt::Display, path::Path, sync::Arc};

use crate::{
    collections::id_arena::{IdArena, IdArenaError},
    impl_sol_ids,
};

impl_sol_ids!(FileId);

/// Every source file of one compilation, `std` and the user crates alike. A [`FileId`] is an index into it, so a
/// [`Span`] names its file without saying which crate it is in. The driver owns the one map.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SourceMap {
    files: IdArena<FileId, Arc<Path>>,
    /// The text of the files that were registered with it: faults are shown from here, never from the disk.
    texts: std::collections::HashMap<FileId, Arc<str>>,
}

impl SourceMap {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a file. `path` is the path the diagnostics show; the file is not touched.
    pub fn insert(&mut self, path: impl Into<std::path::PathBuf>) -> FileId {
        self.files.alloc(path.into().into())
    }

    /// [`SourceMap::insert`] with the text of the file (lossy when it is not UTF-8: that is a fault of its own).
    pub fn insert_with_text(&mut self, path: impl Into<std::path::PathBuf>, text: &[u8]) -> FileId {
        let id = self.insert(path);
        self.texts
            .insert(id, String::from_utf8_lossy(text).into_owned().into());
        id
    }

    /// The text of a file, when it was registered with it.
    pub fn text(&self, id: FileId) -> Option<&str> {
        self.texts.get(&id).map(|text| &**text)
    }

    pub fn get(&self, id: FileId) -> Result<&Arc<Path>, IdArenaError<FileId>> {
        self.files.get(id)
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (FileId, &Arc<Path>)> {
        self.files.iter()
    }
}

#[derive(Debug, Clone)]
pub struct SpanDisplayPath<'a> {
    pub span: Span,
    pub files: &'a SourceMap,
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

    pub fn display_with_span<'a>(&self, files: &'a SourceMap) -> SpanDisplayPath<'a> {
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
