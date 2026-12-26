//! Dev tool: prints the HIR as code-like text, on the shared writer of `utils::visualize`.
//!
//! It prints what the tree *holds*, so the desugared form shows: a `for` is a `for { match .. }`, and the line
//! ends with a `// desugared: for loop` comment. A resolved name prints as the definition it names, a local by its
//! name, a variable of an enclosing body (a capture) by the name it had there. Definitions are named through
//! [`DefinitionNames`], because the HIR alone does not know them (the `DefMap` does).
//!
//! Adding a node: a method next to the other nodes of its kind (`types.rs`, `pattern.rs`, `expression.rs`,
//! `item.rs`); the matches are exhaustive, so the build says where.

mod expression;
mod item;
mod pattern;
#[cfg(test)]
mod tests;
mod types;

use std::collections::HashSet;

use collect::{DefId, DefMap};
use utils::visualize::Writer;

use crate::{Body, BodyId, DesugarKind, Hir, ItemKind};

pub use ast::visualize::{write_literal, write_visibility};

/// How a definition is called in the printout.
pub trait DefinitionNames {
    fn name_of(&self, def: DefId) -> String;
}

impl DefinitionNames for DefMap {
    fn name_of(&self, def: DefId) -> String {
        match self.definition(def) {
            Some(definition) => definition.name().to_string(),
            None => format!("<def {:?}.{}>", def.krate(), def.index()),
        }
    }
}

/// Prints one body: its parameters, then its value.
pub fn body_to_code(hir: &Hir, names: &dyn DefinitionNames, id: BodyId) -> String {
    let mut printer = Visualizer::new(hir, names);
    printer.body_by_id(id);
    printer.finish()
}

/// Prints one item with the bodies it owns inline, or nothing when the crate has no such item.
pub fn item_to_code(hir: &Hir, names: &dyn DefinitionNames, def: DefId) -> String {
    let mut printer = Visualizer::new(hir, names);
    if let Some(item) = hir.item(def) {
        printer.item(item);
    }
    printer.finish()
}

/// Prints every item of the crate in definition order.
pub fn hir_to_code(hir: &Hir, names: &dyn DefinitionNames) -> String {
    // the methods of a trait or impl are printed inside it
    let members: HashSet<DefId> = hir
        .items()
        .flat_map(|item| match &item.kind {
            ItemKind::Trait(declaration) => declaration.methods.iter().copied(),
            ItemKind::Implementation(implementation) => implementation.members.iter().copied(),
            _ => [].iter().copied(),
        })
        .collect();
    let mut items: Vec<_> = hir
        .items()
        // a function declared inside a body is printed there
        .filter(|item| !members.contains(&item.def) && !item.def.is_nested())
        .collect();
    items.sort_by_key(|item| item.def);

    let mut printer = Visualizer::new(hir, names);
    for item in items {
        printer.item(item);
        printer.newline();
    }
    printer.finish()
}

/// The shared [`Writer`] plus what ids are looked up in: the crate's bodies, the names of definitions and the
/// body being printed. The writer is reachable through deref.
pub struct Visualizer<'a> {
    hir: &'a Hir,
    names: &'a dyn DefinitionNames,
    /// the body whose nodes are being printed; none while a signature is printed
    body: Option<&'a Body>,
    /// the names a closure captures, one list for each closure that encloses the node being printed
    captures: Vec<Vec<String>>,
    /// the sugar the line being printed came from
    note: Option<DesugarKind>,
    writer: Writer,
}

impl<'a> Visualizer<'a> {
    pub fn new(hir: &'a Hir, names: &'a dyn DefinitionNames) -> Self {
        Self {
            hir,
            names,
            body: None,
            captures: Vec::new(),
            note: None,
            writer: Writer::new(),
        }
    }

    pub fn finish(self) -> String {
        self.writer.finish()
    }

    pub(crate) fn definition_name(&self, def: DefId) -> String {
        self.names.name_of(def)
    }

    /// Prints `id`'s parameters and value, or a marker when the crate does not have it.
    pub(crate) fn body_by_id(&mut self, id: BodyId) {
        let Some(body) = self.hir.body(id) else {
            self.unprinted(&format!("missing body {}", id.index()));
            return;
        };
        let previous = self.body.replace(body);
        self.body_contents(body);
        self.body = previous;
    }

    /// Prints only the value of a body that is held by an item (a default, an initializer, a length), on the
    /// same line when it is short.
    pub(crate) fn inline_body(&mut self, id: BodyId) {
        let Some(body) = self.hir.body(id) else {
            self.unprinted(&format!("missing body {}", id.index()));
            return;
        };
        let previous = self.body.replace(body);
        self.expression(body.value());
        self.body = previous;
    }

    fn body_contents(&mut self, body: &Body) {
        if !body.parameters().is_empty() {
            self.write("(");
            for (index, local) in body.parameters().iter().enumerate() {
                if index != 0 {
                    self.write(", ");
                }
                self.write(body.local(*local).name.as_str());
            }
            self.write(") => ");
        }
        self.expression(body.value());
        self.flush_note();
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

    /// Marker for something that is missing.
    pub fn unprinted(&mut self, what: &str) {
        self.write("/* unprinted: ");
        self.write(what);
        self.write(" */");
    }

    pub(crate) fn write_local(&mut self, local: crate::LocalId) {
        let body = self.current();
        self.write(body.local(local).name.as_str());
    }

    pub(crate) fn write_label(&mut self, label: crate::LabelId) {
        let body = self.current();
        self.write(body.label(label).name.as_str());
    }

    pub(crate) fn current(&self) -> &'a Body {
        self.body.expect("a node is printed inside a body")
    }

    /// Ends the line with the comment of the sugar it came from, if there was one.
    pub(crate) fn flush_note(&mut self) {
        if let Some(kind) = self.note.take() {
            self.comment(&format!("desugared: {}", kind.description()));
        }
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
