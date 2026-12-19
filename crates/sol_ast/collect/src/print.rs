//! A text form of a [`DefMap`], for snapshot tests and for reading what collect made of a crate.

use std::fmt::Write;

use ast::{Import, ImportRoot, ImportTarget, Visibility};
use utils::span::FileId;

use crate::{DefMap, Namespace};

impl DefMap {
    /// The map as text: the packages, every definition in id order, the unattached methods, the impl blocks, the
    /// imports and the names of every namespace. `file_name` says how a file is written; a snapshot wants a name
    /// that does not depend on the machine.
    pub fn print(&self, file_name: impl Fn(FileId) -> String) -> String {
        let mut text = String::new();
        let out = &mut text;

        let _ = writeln!(
            out,
            "crate {} ({} definitions)",
            &*self.crate_name,
            self.definitions.len()
        );

        let _ = writeln!(out, "\npackages");
        for package in &self.packages {
            let names: Vec<&str> = package.names.iter().map(|name| &**name).collect();
            let shown = if names.is_empty() {
                "(root)".to_string()
            } else {
                names.join(".")
            };
            let _ = writeln!(
                out,
                "  #{} {} {}",
                package.index.0,
                package.folder.display(),
                shown
            );
        }

        let _ = writeln!(out, "\ndefinitions");
        for definition in &self.definitions {
            let _ = writeln!(
                out,
                "  #{:<4} {:<15} {:<11} {}  ({}:{})",
                definition.id.index,
                definition.kind.name(),
                visibility_name(definition.visibility),
                definition.path,
                file_name(definition.file),
                definition.span.start.line,
            );
        }

        if !self.unattached.is_empty() {
            let _ = writeln!(out, "\nunattached");
            for member in &self.unattached {
                let _ = writeln!(out, "  #{} {}", member.id.index, self.path_text(member.id));
            }
        }

        if !self.impls.is_empty() {
            let _ = writeln!(out, "\nimpls");
            for id in &self.impls {
                let _ = writeln!(out, "  #{} {}", id.index, self.path_text(*id));
            }
        }

        if !self.imports.is_empty() {
            let _ = writeln!(out, "\nimports");
            for record in &self.imports {
                let _ = writeln!(
                    out,
                    "  {} [{}]: {}",
                    file_name(record.file),
                    self.package(record.package).folder.display(),
                    import_text(&record.import)
                );
            }
        }

        let _ = writeln!(out, "\nnames");
        for package in &self.packages {
            for namespace in [Namespace::Type, Namespace::Value] {
                let names = self.names_in(package.index, namespace);
                if names.is_empty() {
                    continue;
                }
                let names: Vec<&str> = names.iter().map(|name| &**name).collect();
                let _ = writeln!(
                    out,
                    "  {} {}: {}",
                    package.folder.display(),
                    namespace,
                    names.join(", ")
                );
            }
        }

        text
    }

    fn path_text(&self, id: crate::DefId) -> String {
        self.path(id)
            .map(|path| path.to_string())
            .unwrap_or_default()
    }
}

fn visibility_name(visibility: Visibility) -> &'static str {
    match visibility {
        Visibility::Private => "private",
        Visibility::PubThis => "pub(this)",
        Visibility::PubCrate => "pub(crate)",
        Visibility::Pub => "pub",
    }
}

/// An import the way it is written, with the groups spelled out: `pub import crate.net.{this, Tcp as T}`.
fn import_text(import: &Import) -> String {
    let mut text = String::new();
    match import.visibility {
        Visibility::Private => {}
        other => {
            text.push_str(visibility_name(other));
            text.push(' ');
        }
    }
    text.push_str("import ");

    match &import.root {
        ImportRoot::Crate => text.push_str("crate"),
        ImportRoot::Local { .. } => {}
        ImportRoot::External(name) => text.push_str(&name.str),
    }
    for segment in import.segments.iter() {
        text.push('.');
        text.push_str(&segment.str);
    }

    match &import.target {
        ImportTarget::Glob => text.push_str(".*"),
        // the name is the last of the segments already
        ImportTarget::Package { .. } => {}
        ImportTarget::Items { items, this } => {
            let mut parts: Vec<String> = vec![];
            if *this {
                parts.push("this".to_string());
            }
            for item in items.iter() {
                match &item.alias {
                    Some(alias) => parts.push(format!("{} as {}", &*item.name.str, &*alias.str)),
                    None => parts.push(item.name.str.to_string()),
                }
            }
            text.push_str(&format!(".{{{}}}", parts.join(", ")));
        }
    }

    if let Some(alias) = &import.alias {
        text.push_str(" as ");
        text.push_str(&alias.str);
    }
    text
}
