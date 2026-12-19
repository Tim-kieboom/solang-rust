//! Dev tool: prints the AST back as code-like text.
//!
//! This prints what the tree *holds*, not the text that was parsed. Anything the
//! parser desugars or drops stays that way (`a += 1` prints as `a = a + 1`, an
//! `import ( .. )` block prints as separate `import` lines, comments are gone).
//!
//! Adding a node:
//! 1. add a method that prints it next to the other nodes of its kind
//!    (`statement.rs`, `expression.rs`, ...) as `impl Visualize for ..` or a `Visualizer` method.
//! 2. statements/patterns are matched exhaustively, so the build tells you where to add it.
//! 3. expressions are matched exhaustively too. `unprinted` only marks an id missing from the arena.

mod attribute;
mod declaration;
mod expression;
mod file;
mod function;
mod import;
mod literal;
mod mol_type;
mod statement;
#[cfg(test)]
mod tests;

use std::fmt::Write;

use crate::{BodyId, Crate, ExpressionId, File, FunctionId, StatementId, TypeNode};

/// Anything that can print itself with a [`Visualizer`].
pub trait Visualize {
    fn visualize(&self, v: &mut Visualizer<'_>);
}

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

/// Output buffer plus the crate that ids are looked up in.
pub struct Visualizer<'a> {
    krate: &'a Crate,
    out: String,
    depth: usize,
}

const INDENT: &str = "    ";

impl<'a> Visualizer<'a> {
    pub fn new(krate: &'a Crate) -> Self {
        Self {
            krate,
            out: String::new(),
            depth: 0,
        }
    }

    pub fn finish(self) -> String {
        self.out
    }

    pub fn write(&mut self, text: &str) {
        self.out.push_str(text);
    }

    pub fn write_fmt(&mut self, arg: std::fmt::Arguments<'_>) {
        self.out.write_fmt(arg).expect("no fmt error");
    }

    /// Ends the current line and indents the next one.
    pub fn newline(&mut self) {
        self.out.push('\n');
        for _ in 0..self.depth {
            self.out.push_str(INDENT);
        }
    }

    /// Runs `inner` one indent level deeper.
    pub fn indented(&mut self, inner: impl FnOnce(&mut Self)) {
        self.depth += 1;
        inner(self);
        self.depth -= 1;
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
