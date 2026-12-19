mod backtace;
pub use crate::fault::backtace::*;

use std::{fmt::Display, marker::PhantomData, path::Path, sync::Arc};

use serde::ser::Error;

use crate::{
    bitflags,
    collections::id_arena::IdArena,
    colors, define_str_enum,
    span::{FileId, Span},
};

pub trait Faultable<T: Display>: Sized {
    fn kind(&self) -> &T;
    fn span(&self) -> &Span;
    fn mode(&self) -> &FaultMode;
    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &crate::fault::Backtrace;

    fn new_fault(kind: T, span: Span, mode: FaultMode) -> Self;
    fn new_error(kind: impl Into<T>, span: Span) -> Self {
        Self::new_fault(kind.into(), span, FaultMode::Error)
    }

    fn new_warning(kind: impl Into<T>, span: Span) -> Self {
        Self::new_fault(kind.into(), span, FaultMode::Warning)
    }

    fn new_note(kind: impl Into<T>, span: Span) -> Self {
        Self::new_fault(kind.into(), span, FaultMode::Note)
    }

    fn new_empty_span(kind: impl Into<T>) -> Self {
        Self::new_fault(kind.into(), Span::new_error(), FaultMode::Error)
    }

    fn to_display<'a>(
        &'a self,
        files: &'a IdArena<FileId, Arc<Path>>,
        mode: DisplayErrorMode,
    ) -> DisplayFault<'a, T, Self> {
        DisplayFault {
            mode,
            files,
            error: self,
            _t: PhantomData,
        }
    }
}

define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum FaultMode {
        Warning => "Warning",
        Error => "Error",
        Note => "Note",
    }
}

bitflags! {
    #[derive(Debug, Clone, Copy)]
    pub struct DisplayErrorMode: u8 {
        NONE = 0,
        WITH_COLOR = 1 << 0,
        WITH_PREVIEW = 1 << 1,
        WITH_BACKTRACE = 1 << 2,
    }
}

pub struct DisplayFault<'a, T: std::fmt::Display, F: Faultable<T>> {
    error: &'a F,
    files: &'a IdArena<FileId, Arc<Path>>,
    mode: DisplayErrorMode,
    _t: PhantomData<T>,
}

impl<'a, T: Display, F: Faultable<T>> Display for DisplayFault<'a, T, F> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = self.files.get(self.error.span().path).ok();

        #[cfg(debug_assertions)]
        if self.mode.contains(DisplayErrorMode::WITH_BACKTRACE) {
            display_backtrace(f, self.error.backtrace(), self.mode)?;
        }

        display_message(f, self.error, path.map(|a| a.as_ref()), self.mode)?;

        if let Some(path) = path
            && self.mode.contains(DisplayErrorMode::WITH_PREVIEW)
        {
            '\n'.fmt(f)?;
            let with_color = self.mode.contains(DisplayErrorMode::WITH_COLOR);
            if with_color {
                colors::BRIGHT_WHITE.fmt(f)?;
            }

            display_snippet(f, self.error.span(), path)?;

            if with_color {
                colors::DEFAULT.fmt(f)?;
            }
        }

        Ok(())
    }
}

fn display_backtrace(
    f: &mut std::fmt::Formatter<'_>,
    backtrace: &Backtrace,
    mode: DisplayErrorMode,
) -> std::fmt::Result {
    const MAX: usize = 20;

    let with_color = mode.contains(DisplayErrorMode::WITH_COLOR);
    if with_color {
        colors::BRIGHT_RED.fmt(f)?;
    }

    if !backtrace.symbols.is_empty() {
        "Backtrace:\n".fmt(f)?;
    }

    let last = MAX.min(backtrace.symbols.len());
    for symbol in &backtrace.symbols[..last] {
        ' '.fmt(f)?;
        symbol.fmt(f)?;
        '\n'.fmt(f)?;
    }

    if with_color {
        colors::DEFAULT.fmt(f)?;
    }
    Ok(())
}

fn display_message<T: Display>(
    f: &mut std::fmt::Formatter<'_>,
    error: &impl Faultable<T>,
    path: Option<&Path>,
    mode: DisplayErrorMode,
) -> std::fmt::Result {
    let (tag_color, msg_color, default) = if mode.contains(DisplayErrorMode::WITH_COLOR) {
        (
            severity_color(&error.mode()),
            colors::BRIGHT_BLUE,
            colors::DEFAULT,
        )
    } else {
        ("", "", "")
    };

    let tag = error.mode().as_str();
    let span = error.span();
    let msg = error.kind();

    match path {
        Some(path) => {
            let path = path.as_os_str().to_string_lossy();

            format_args!("{tag_color}{tag}:{msg_color} at {path}:{span}\n{msg}{default}").fmt(f)
        }

        None => format_args!("{tag_color}{tag}:{msg_color} {msg}{default}").fmt(f),
    }
}

fn display_snippet(f: &mut std::fmt::Formatter<'_>, span: &Span, path: &Path) -> std::fmt::Result {
    // used for `begin_space` to avoid allocation
    const BIG_EMPTY_STRING: &str = "                                                 ";

    let start_line = span.start.line;
    let number_len = get_usize_string_len(start_line) + 3;
    let begin_space = &BIG_EMPTY_STRING[0..number_len];

    let source = std::fs::read_to_string(path)
        .map_err(|err| std::fmt::Error::custom(format!("failed to read sourcefile: {err}")))?;

    let mut lines = source.lines();
    if span.start.line == 0 || span.end.line == 0 {
        return Ok(());
    }

    for _ in 0..(span.start.line.saturating_sub(2)) {
        lines.next();
    }

    let prev_line = if span.start.line == 1 {
        None
    } else {
        lines.next()
    };

    let mut all_remaining_lines = vec![];
    for line in lines {
        all_remaining_lines.push(line);
    }

    if all_remaining_lines.is_empty() {
        return Ok(());
    }

    let start_idx = 0;
    let end_idx = (span.end.line.saturating_sub(span.start.line))
        .min(all_remaining_lines.len().saturating_sub(1));
    let span_lines = &all_remaining_lines[start_idx..=end_idx];
    let next_line = all_remaining_lines.get(end_idx + 1).cloned();

    let max_len = [
        prev_line.as_ref().map(|s| s.len()).unwrap_or(0),
        span_lines.iter().map(|s| s.len()).max().unwrap_or(0),
        next_line.as_ref().map(|s| s.len()).unwrap_or(0),
    ]
    .into_iter()
    .max()
    .unwrap_or(0);

    if let Some(line) = &prev_line {
        let begin = format!("{}.", span.start.line.saturating_sub(1));
        let len = (begin.len() as i64 - begin_space.len() as i64).unsigned_abs() as usize;
        let spaces = " ".repeat(len);
        write!(f, "{spaces}{begin}│ {}\n", line)?;
    }

    for (i, line) in span_lines.iter().enumerate() {
        let line_num = span.start.line + i;
        let begin = format!("{}.", line_num);
        let len = (begin.len() as i64 - begin_space.len() as i64).unsigned_abs() as usize;
        let spaces = " ".repeat(len);

        write!(f, "{spaces}{begin}│ {}\n", line)?;

        if i == 0 {
            let start_col = span.start.offset.max(1);
            let span_len = span.end.offset.max(1).saturating_sub(start_col);
            let spaces_before = " ".repeat(start_col.saturating_sub(1));
            let carets = "^".repeat(span_len);
            write!(f, "{begin_space}│ {spaces_before}{carets}\n")?;
        } else if i < span_lines.len().saturating_sub(1) {
            let carets = "^".repeat(line.len());
            write!(f, "{begin_space}│ {carets}\n")?;
        } else {
            let end_col = span.end.offset.max(1);
            let carets = "^".repeat(end_col.saturating_sub(1).max(1));
            write!(f, "{begin_space}│ {carets}\n")?;
        }
    }

    if let Some(line) = next_line {
        let begin = format!("{}.", span.end.line + 1);
        let len = (begin.len() as i64 - begin_space.len() as i64).unsigned_abs() as usize;
        let spaces = " ".repeat(len);
        write!(f, "{spaces}{begin}│ {}\n", line)?;
    }

    write!(f, "{begin_space}└──{:─<1$}\n", "", max_len)?;
    Ok(())
}

fn severity_color(mode: &FaultMode) -> &'static str {
    match mode {
        FaultMode::Note => colors::BRIGHT_BLUE,
        FaultMode::Error => colors::RED,
        FaultMode::Warning => colors::YELLOW,
    }
}

/// eq to `number.to_string().len()` without allocation
fn get_usize_string_len(number: usize) -> usize {
    (number.checked_ilog10().unwrap_or(0) + 1) as usize
}
