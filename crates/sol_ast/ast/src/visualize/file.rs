use crate::{
    File, StatementKind, TypeNode, TypeNodeKind,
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
    /// in the file and is printed there, so they are skipped here. A member type is printed
    /// with its owner: it may stand nowhere else.
    pub(super) fn print_statements(&mut self, ids: impl Iterator<Item = crate::StatementId>) {
        let krate = self.krate;
        let ids: Vec<_> = ids.collect();
        let kind = |id| {
            krate
                .statements
                .get(id)
                .ok()
                .map(|statement| &statement.kind)
        };
        let mut first = true;
        for id in ids.iter().copied() {
            let skipped = matches!(
                kind(id),
                Some(StatementKind::Import | StatementKind::MemberType { .. })
            );
            if skipped {
                continue;
            }

            if !first {
                self.newline();
            }
            first = false;
            self.statement(id);

            let owner = match kind(id) {
                Some(StatementKind::Struct(declaration)) => &declaration.name,
                Some(StatementKind::Enum(declaration)) => &declaration.name,
                _ => continue,
            };
            let members: Vec<_> = ids
                .iter()
                .filter_map(|id| match kind(*id) {
                    Some(StatementKind::MemberType {
                        owner: of, item, ..
                    }) if names(of, &owner.str) => Some(*item),
                    _ => None,
                })
                .collect();
            if members.is_empty() {
                continue;
            }
            self.write("::");
            self.braces(|v| v.print_statements(members.into_iter()));
        }
    }
}

fn names(owner: &TypeNode, name: &str) -> bool {
    match &owner.kind {
        TypeNodeKind::Custom(owner) | TypeNodeKind::Generic { name: owner, .. } => &**owner == name,
        _ => false,
    }
}
