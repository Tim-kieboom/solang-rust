mod backtrace;
mod details;
mod render;
pub use crate::backtrace::*;
pub use crate::details::{Details, Fix, FixSafety, Label};
#[cfg(test)]
mod tests;

use std::{fmt::Display, marker::PhantomData};

use utils::{
    bitflags, colors, define_str_enum,
    span::{SourceMap, Span},
};

pub trait Faultable<T: Display>: Sized {
    fn kind(&self) -> &T;
    fn span(&self) -> &Span;
    fn mode(&self) -> &FaultMode;
    /// The name the fault has in GRAMMAR, the one in its header.
    fn name(&self) -> &'static str;
    fn details(&self) -> &Details;
    fn details_mut(&mut self) -> &mut Details;
    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &crate::Backtrace;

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

    /// Says `message` at the span of the fault.
    fn with_primary(mut self, message: impl Into<Box<str>>) -> Self {
        self.details_mut().set_primary(message.into());
        self
    }

    /// Adds another place, in this file or another one.
    fn with_label(mut self, span: Span, message: impl Into<Box<str>>) -> Self {
        let message = message.into();
        self.details_mut().add_label(Label { span, message });
        self
    }

    fn with_note(mut self, note: impl Into<Box<str>>) -> Self {
        self.details_mut().add_note(note.into());
        self
    }

    fn with_fix(mut self, fix: Fix) -> Self {
        self.details_mut().add_fix(fix);
        self
    }

    fn to_display<'a>(
        &'a self,
        files: &'a SourceMap,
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
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    files: &'a SourceMap,
    mode: DisplayErrorMode,
    _t: PhantomData<T>,
}

impl<'a, T: Display, F: Faultable<T>> Display for DisplayFault<'a, T, F> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        #[cfg(debug_assertions)]
        if self.mode.contains(DisplayErrorMode::WITH_BACKTRACE) {
            display_backtrace(f, self.error.backtrace(), self.mode)?;
        }

        display_header(f, self.files, self.error, self.mode)?;
        let details = self.error.details();
        render::display_places(f, self.files, self.error.span(), details, self.mode)?;
        render::display_notes(f, details)
    }
}

#[cfg(debug_assertions)]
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

/// `Error[Name] at path:line:from - to:` and the message under it.
fn display_header<T: Display>(
    f: &mut std::fmt::Formatter<'_>,
    files: &SourceMap,
    error: &impl Faultable<T>,
    mode: DisplayErrorMode,
) -> std::fmt::Result {
    let (tag_color, msg_color, default) = if mode.contains(DisplayErrorMode::WITH_COLOR) {
        (
            severity_color(error.mode()),
            colors::BRIGHT_BLUE,
            colors::DEFAULT,
        )
    } else {
        ("", "", "")
    };

    let tag = error.mode().as_str();
    let name = error.name();
    let message = error.kind();
    write!(f, "{tag_color}{tag}[{name}]")?;
    match render::location(files, error.span()) {
        Some(at) => writeln!(f, "{msg_color} at {at}:")?,
        None => writeln!(f, ":{msg_color}")?,
    }
    writeln!(f, "{message}{default}")
}

fn severity_color(mode: &FaultMode) -> &'static str {
    match mode {
        FaultMode::Note => colors::BRIGHT_BLUE,
        FaultMode::Error => colors::RED,
        FaultMode::Warning => colors::YELLOW,
    }
}
