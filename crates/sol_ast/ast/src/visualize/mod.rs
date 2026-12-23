//! Dev tool: prints the AST back as code-like text, on the shared writer of `utils::visualize`.
//!
//! This prints what the tree *holds*, not the text that was parsed. Anything the
//! parser desugars or drops stays that way (`a += 1` prints as `a = a + 1`, an
//! `import ( .. )` block prints as separate `import` lines, comments are gone).
//!
//! Adding a node:
//! 1. add a method that prints it next to the other nodes of its kind
//!    (`statement.rs`, `expression.rs`, ...) as `impl Visualize<Visualizer<'_>> for ..` or a `Visualizer` method.
//! 2. statements/patterns are matched exhaustively, so the build tells you where to add it.
//! 3. expressions are matched exhaustively too. `unprinted` only marks an id missing from the arena.

mod attribute;
mod declaration;
mod expression;
mod file;
mod function;
mod import;
pub use declaration::visibility as write_visibility;
pub use import::write_import;
mod literal;
mod node_type;
mod statement;
#[cfg(test)]
mod tests;

use crate::{BodyId, Crate, ExpressionId, File, FunctionId, StatementId, TypeNode};

pub use utils::visualize::{Visualize, Writer};

/// Prints every package and file of the crate.
pub fn crate_to_code(krate: &Crate) -> String {
    let mut v = Visualizer::new(krate);
    for (_, package) in krate.packages.iter() {
        v.write("// package ");
        v.write(&package.name);
        v.newline();
        for file in package.files.iter() {
            v.write(&format!("// file {:?}", file.id));
            v.newline();
            file.visualize(&mut v);
            v.newline();
        }
    }
    v.finish()
}

/// Prints one file (its imports first, then its items).
pub fn file_to_code(krate: &Crate, file: &File) -> String {
    let mut v = Visualizer::new(krate);
    file.visualize(&mut v);
    v.finish()
}

/// The shared [`Writer`] plus the crate that ids are looked up in. The writer is reachable through deref, so
/// `write`, `newline` and `write_fmt` are the writer's.
pub struct Visualizer<'a> {
    krate: &'a Crate,
    writer: Writer,
}

impl<'a> Visualizer<'a> {
    pub fn new(krate: &'a Crate) -> Self {
        Self {
            krate,
            writer: Writer::new(),
        }
    }

    pub fn finish(self) -> String {
        self.writer.finish()
    }

    /// Runs `inner` one indent level deeper.
    pub fn indented(&mut self, inner: impl FnOnce(&mut Self)) {
        self.writer.enter();
        inner(self);
        self.writer.leave();
    }

    /// Prints `{ .. }` around `inner` on separate lines.
    pub fn braces(&mut self, inner: impl FnOnce(&mut Self)) {
        self.write("{");
        self.indented(|v| {
            v.newline();
            inner(v);
        });
        self.newline();
        self.write("}");
    }

    /// Marker for something that has no printer (yet) or is missing from the arena.
    pub fn unprinted(&mut self, what: &str) {
        self.write("/* unprinted: ");
        self.write(what);
        self.write(" */");
    }

    pub fn expression(&mut self, id: ExpressionId) {
        match self.krate.expressions.get(id) {
            Ok(node) => node.visualize(self),
            Err(_) => self.unprinted(&format!("missing {id:?}")),
        }
    }

    pub fn statement(&mut self, id: StatementId) {
        match self.krate.statements.get(id) {
            Ok(node) => node.visualize(self),
            Err(_) => self.unprinted(&format!("missing {id:?}")),
        }
    }

    pub fn body(&mut self, id: BodyId) {
        match self.krate.bodies.get(id) {
            Ok(node) => node.visualize(self),
            Err(_) => self.unprinted(&format!("missing {id:?}")),
        }
    }

    pub fn function(&mut self, id: FunctionId) {
        match self.krate.functions.get(id) {
            Ok(node) => node.visualize(self),
            Err(_) => self.unprinted(&format!("missing {id:?}")),
        }
    }

    pub fn ty(&mut self, id: &TypeNode) {
        id.visualize(self);
    }
}

impl std::ops::Deref for Visualizer<'_> {
    type Target = Writer;

    fn deref(&self) -> &Writer {
        &self.writer
    }
}

impl std::ops::DerefMut for Visualizer<'_> {
    fn deref_mut(&mut self) -> &mut Writer {
        &mut self.writer
    }
}
