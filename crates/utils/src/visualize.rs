//! The one way every crate prints its data for a human: sol syntax, so a sol highlighter can show it, with
//! everything the data knows beyond the code in a `// ...` comment at the end of the line.
//!
//! * [`Writer`] is the output: text, indentation and the comment column. It knows nothing about any crate.
//! * [`Visualize`] is what a thing implements to print itself. The printer is the writer plus whatever the crate
//!   needs to look things up (the AST needs its arena, collect needs its map), so each crate has its own printer
//!   type that wraps a [`Writer`].
//! * Each crate has a `visualize` module with free functions named `..._to_code` that return the text.
//!
//! The text has to be deterministic: snapshots depend on it.

use std::fmt::Write;

#[cfg(test)]
#[path = "visualize_tests.rs"]
mod tests;

/// Where the code of a line ends and its comment starts, so the comments line up.
pub const COMMENT_COLUMN: usize = 44;

const INDENT: &str = "    ";

/// A thing that prints itself with a printer of its crate.
pub trait Visualize<Printer> {
    fn visualize(&self, printer: &mut Printer);
}

/// Output buffer with the current indentation.
#[derive(Debug, Default)]
pub struct Writer {
    out: String,
    depth: usize,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn finish(self) -> String {
        self.out
    }

    pub fn write(&mut self, text: &str) {
        self.out.push_str(text);
    }

    pub fn write_fmt(&mut self, arguments: std::fmt::Arguments<'_>) {
        self.out.write_fmt(arguments).expect("no fmt error");
    }

    /// Ends the current line and indents the next one.
    pub fn newline(&mut self) {
        self.out.push('\n');
        for _ in 0..self.depth {
            self.out.push_str(INDENT);
        }
    }

    /// One indent level deeper, until [`Writer::leave`].
    pub fn enter(&mut self) {
        self.depth += 1;
    }

    pub fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Runs `inner` one indent level deeper.
    pub fn indented(&mut self, inner: impl FnOnce(&mut Self)) {
        self.enter();
        inner(self);
        self.leave();
    }

    /// Prints `{ .. }` around `inner` on separate lines.
    pub fn braces(&mut self, inner: impl FnOnce(&mut Self)) {
        self.write("{");
        self.indented(|writer| {
            writer.newline();
            inner(writer);
        });
        self.newline();
        self.write("}");
    }

    /// Ends the current line of code with a comment, at [`COMMENT_COLUMN`] so the comments of a block line up
    /// (two spaces after code that is longer than that).
    pub fn comment(&mut self, text: &str) {
        let line_start = self.out.rfind('\n').map_or(0, |at| at + 1);
        let width = self.out[line_start..].chars().count();
        let padding = COMMENT_COLUMN.saturating_sub(width).max(2);

        for _ in 0..padding {
            self.out.push(' ');
        }
        self.out.push_str("// ");
        self.out.push_str(text);
    }
}
