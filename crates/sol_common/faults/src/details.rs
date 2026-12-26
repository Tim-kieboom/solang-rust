//! What a fault says besides its message: other places, notes and fixes (GRAMMAR 7.1).

use utils::span::Span;

/// A place with something to say about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub span: Span,
    pub message: Box<str>,
}

/// May a fix be applied without a person looking at it?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixSafety {
    /// A rewrite of the syntax with the same meaning.
    Safe,
    /// A guess, or a change in meaning.
    Suggested,
}

/// A change of the source that may repair a fault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    /// What is replaced; an empty span inserts.
    pub span: Span,
    pub replacement: Box<str>,
    pub message: Box<str>,
    pub safety: FixSafety,
}

impl Fix {
    /// A guess that puts `replacement` in place of what is at `span`.
    pub fn suggested(
        span: Span,
        replacement: impl Into<Box<str>>,
        message: impl Into<Box<str>>,
    ) -> Self {
        Self {
            span,
            replacement: replacement.into(),
            message: message.into(),
            safety: FixSafety::Suggested,
        }
    }

    /// A guess that writes `text` before what is at `span`.
    pub fn before(span: Span, text: impl Into<Box<str>>, message: impl Into<Box<str>>) -> Self {
        let span = Span {
            end: span.start,
            ..span
        };
        Self::suggested(span, text, message)
    }

    /// A guess that writes `text` after what is at `span`.
    pub fn after(span: Span, text: impl Into<Box<str>>, message: impl Into<Box<str>>) -> Self {
        let span = Span {
            start: span.end,
            ..span
        };
        Self::suggested(span, text, message)
    }
}

/// Most faults have none of this, and it then takes one pointer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Details(Option<Box<Extra>>);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Extra {
    primary: Option<Box<str>>,
    labels: Vec<Label>,
    notes: Vec<Box<str>>,
    fixes: Vec<Fix>,
}

impl Details {
    /// What is said about the span of the fault itself.
    pub fn primary(&self) -> Option<&str> {
        self.0.as_ref()?.primary.as_deref()
    }

    pub fn labels(&self) -> &[Label] {
        self.0.as_ref().map_or(&[], |extra| &extra.labels)
    }

    /// The places the labels mark, to change how much of the source they cover.
    pub fn label_spans_mut(&mut self) -> impl Iterator<Item = &mut Span> {
        let labels = self.0.iter_mut().flat_map(|extra| &mut extra.labels);
        labels.map(|label| &mut label.span)
    }

    pub fn notes(&self) -> &[Box<str>] {
        self.0.as_ref().map_or(&[], |extra| &extra.notes)
    }

    pub fn fixes(&self) -> &[Fix] {
        self.0.as_ref().map_or(&[], |extra| &extra.fixes)
    }

    pub(crate) fn set_primary(&mut self, message: Box<str>) {
        self.extra().primary = Some(message);
    }

    pub(crate) fn add_label(&mut self, label: Label) {
        self.extra().labels.push(label);
    }

    pub(crate) fn add_note(&mut self, note: Box<str>) {
        self.extra().notes.push(note);
    }

    pub(crate) fn add_fix(&mut self, fix: Fix) {
        self.extra().fixes.push(fix);
    }

    fn extra(&mut self) -> &mut Extra {
        self.0.get_or_insert_default()
    }
}
