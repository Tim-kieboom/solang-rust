//! A text form of a [`DefMap`], for snapshot tests and for reading what collect made of a crate. It is written
//! with the shared writer of `utils::visualize`, like the printer of the AST.

mod definition;
mod names;

use std::ops::{Deref, DerefMut};

use ast::visualize::write_import;
use utils::{
    span::FileId,
    visualize::{Visualize, Writer},
};

use crate::{DefMap, Definition, PackageIndex};

/// The map as text in sol syntax, so a sol highlighter can show it: a package is a comment, a file is a comment
/// with its imports and the definitions of the file below it, and what the map knows about a definition (its id,
/// its path and its line) is a comment at the end of its line.
///
/// ```text
/// // package src/simple (simple)
///
/// // file src/simple/structs.sol
/// pub struct Data(                  // #7 app.simple.Data :5
///     text,                         // #8 app.simple.Data::text :6
/// )
/// Data::value()                     // #9 app.simple.Data::value :12
/// ```
///
/// Only names, visibility and the shape of the declarations are known at this stage, so the types, the
/// parameters and the bodies are left out. `file_name` says how a file is written; a snapshot wants a name that
/// does not depend on the machine.
pub fn map_to_code(map: &DefMap, file_name: impl Fn(FileId) -> String) -> String {
    let mut printer = Printer::new(map);

    printer.write(&format!(
        "// crate {} ({} definitions)",
        &*map.crate_name,
        map.definitions.len()
    ));
    printer.newline();

    for package in &map.packages {
        let files = map.files_of(package.index);
        if files.is_empty() {
            continue;
        }

        let names: Vec<&str> = package.names.iter().map(|name| &**name).collect();
        let shown = if names.is_empty() {
            "(root)".to_string()
        } else {
            format!("({})", names.join("."))
        };
        printer.newline();
        printer.write(&format!(
            "// package {} {}",
            package.folder.display(),
            shown
        ));
        printer.newline();

        for file in files {
            printer.newline();
            printer.write(&format!("// file {}", file_name(file)));
            printer.newline();
            printer.file(package.index, file);
        }
    }

    printer.names();
    printer.finish()
}

/// The shared writer plus the map the definitions are looked up in.
pub(crate) struct Printer<'a> {
    map: &'a DefMap,
    writer: Writer,
}

impl<'a> Printer<'a> {
    fn new(map: &'a DefMap) -> Self {
        Self {
            map,
            writer: Writer::new(),
        }
    }

    fn finish(self) -> String {
        self.writer.finish()
    }

    /// The imports of the file, then its definitions, one line each.
    fn file(&mut self, package: PackageIndex, file: FileId) {
        let map = self.map;

        for record in &map.imports {
            if record.package == package && record.file == file {
                write_import(&mut self.writer, record.import());
                self.newline();
            }
        }

        for definition in &map.definitions {
            if definition.package == package
                && definition.file == file
                && !definition::is_nested(map, definition)
            {
                definition.visualize(self);
                self.newline();
            }
        }
    }

    /// Runs `inner` one indent level deeper.
    fn indented(&mut self, inner: impl FnOnce(&mut Self)) {
        self.writer.enter();
        inner(self);
        self.writer.leave();
    }

    /// `code` with what the map knows about the definition at the end of the line.
    fn annotated(&mut self, code: &str, definition: &Definition) {
        self.write(code);
        self.comment(&format!(
            "#{} {} :{}",
            definition.id.index, definition.path, definition.span.start.line
        ));
    }
}

impl Deref for Printer<'_> {
    type Target = Writer;

    fn deref(&self) -> &Writer {
        &self.writer
    }
}

impl DerefMut for Printer<'_> {
    fn deref_mut(&mut self) -> &mut Writer {
        &mut self.writer
    }
}

impl DefMap {
    /// The files that have an import or a definition in `package`, in the order they were parsed.
    fn files_of(&self, package: PackageIndex) -> Vec<FileId> {
        let mut files: Vec<FileId> = self
            .definitions
            .iter()
            .filter(|definition| definition.package == package)
            .map(|definition| definition.file)
            .chain(
                self.imports
                    .iter()
                    .filter(|record| record.package == package)
                    .map(|record| record.file),
            )
            .collect();
        files.sort();
        files.dedup();
        files
    }
}
