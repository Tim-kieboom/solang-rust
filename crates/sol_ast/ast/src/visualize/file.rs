use crate::{
    File, StatementKind,
    visualize::{Visualize, Visualizer},
};

impl Visualize<Visualizer<'_>> for File {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        for attribute in self.attributes.iter() {
            attribute.visualize(v);
            v.newline();
        }

        for import in self.imports.iter() {
            import.visualize(v);
            v.newline();
        }

        v.print_statements(self.items.iter().copied());
    }
}

impl<'a> Visualizer<'a> {
    /// One statement per line. `Import` statements only mark a place, the import data lives
    /// in the file and is printed there, so they are skipped here.
    pub(super) fn print_statements(&mut self, ids: impl Iterator<Item = crate::StatementId>) {
        let mut first = true;
        for id in ids {
            let is_import = self
                .krate
                .statements
                .get(id)
                .is_ok_and(|statement| matches!(statement.kind, StatementKind::Import));
            if is_import {
                continue;
            }

            if !first {
                self.newline();
            }
            first = false;
            self.statement(id);
        }
    }
}
