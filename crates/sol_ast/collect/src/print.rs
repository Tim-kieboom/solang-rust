//! A text form of a [`DefMap`], for snapshot tests and for reading what collect made of a crate.

use std::fmt::Write;

use ast::{Import, ImportRoot, ImportTarget, Visibility};
use utils::span::FileId;

use crate::{DefKind, DefMap, Definition, Namespace, PackageIndex, SegmentKind};

impl DefMap {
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
    pub fn print(&self, file_name: impl Fn(FileId) -> String) -> String {
        let mut printer = Printer {
            map: self,
            out: String::new(),
        };

        let _ = writeln!(
            printer.out,
            "// crate {} ({} definitions)",
            &*self.crate_name,
            self.definitions.len()
        );

        for package in &self.packages {
            let files = self.files_of(package.index);
            if files.is_empty() {
                continue;
            }

            let names: Vec<&str> = package.names.iter().map(|name| &**name).collect();
            let shown = if names.is_empty() {
                "(root)".to_string()
            } else {
                format!("({})", names.join("."))
            };
            let _ = writeln!(
                printer.out,
                "\n// package {} {}",
                package.folder.display(),
                shown
            );

            for file in files {
                let _ = writeln!(printer.out, "\n// file {}", file_name(file));
                printer.file(package.index, file);
            }
        }

        printer.names();
        printer.out
    }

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

/// Where the code of a line ends and its comment starts, so the comments line up.
const COMMENT_COLUMN: usize = 44;

struct Printer<'a> {
    map: &'a DefMap,
    out: String,
}

impl<'a> Printer<'a> {
    fn file(&mut self, package: PackageIndex, file: FileId) {
        for record in &self.map.imports {
            if record.package == package && record.file == file {
                let _ = writeln!(self.out, "{}", import_text(&record.import));
            }
        }

        for definition in &self.map.definitions {
            if definition.package == package
                && definition.file == file
                && !self.is_nested(definition)
            {
                self.definition(definition);
            }
        }
    }

    /// Fields, variants and trait methods are written inside the declaration they belong to.
    fn is_nested(&self, definition: &Definition) -> bool {
        let nested_kind = matches!(
            definition.kind,
            DefKind::Field | DefKind::Variant | DefKind::TraitMethod | DefKind::AssociatedType
        );
        let parent_is_here = definition
            .parent
            .and_then(|parent| self.map.definition(parent))
            .is_some_and(|parent| parent.file == definition.file);
        nested_kind && parent_is_here
    }

    fn definition(&mut self, definition: &Definition) {
        let visibility = visibility_prefix(definition.visibility);
        let name = &*definition.name;
        let members = self.nested_members(definition);

        match definition.kind {
            DefKind::Struct | DefKind::Union | DefKind::Enum => {
                let keyword = definition.kind.name();
                if members.is_empty() {
                    self.line(&format!("{visibility}{keyword} {name}()"), definition);
                    return;
                }
                self.line(&format!("{visibility}{keyword} {name}("), definition);
                for member in members {
                    let prefix = match member.kind {
                        // a variant is as visible as its declaration
                        DefKind::Variant => "",
                        _ => visibility_prefix(member.visibility),
                    };
                    self.nested(&format!("{prefix}{},", &*member.name), member);
                }
                self.out.push_str(")\n");
            }
            DefKind::Trait => {
                if members.is_empty() {
                    self.line(&format!("{visibility}trait {name} {{}}"), definition);
                    return;
                }
                self.line(&format!("{visibility}trait {name} {{"), definition);
                for member in members {
                    self.nested(&format!("{}()", &*member.name), member);
                }
                self.out.push_str("}\n");
            }
            DefKind::Function => self.line(&format!("{visibility}{name}()"), definition),
            DefKind::Constant | DefKind::Global => {
                self.line(&format!("{visibility}const {name}"), definition);
            }
            DefKind::TypeAlias | DefKind::AssociatedType => {
                self.line(&format!("{visibility}type {name}"), definition);
            }
            DefKind::Method | DefKind::TraitMethod => {
                let receiver = self.receiver(definition);
                self.line(&format!("{visibility}{receiver}::{name}()"), definition);
            }
            DefKind::Cast => {
                let receiver = self.receiver(definition);
                self.line(&format!("{visibility}{receiver}::This.()"), definition);
            }
            DefKind::Field | DefKind::Variant => {
                let receiver = self.receiver(definition);
                self.line(&format!("{receiver}::{name}"), definition);
            }
            DefKind::Impl => {
                let receiver = self.receiver(definition);
                let head = if receiver.is_empty() {
                    "impl {}".to_string()
                } else {
                    format!("{receiver}::impl {{}}")
                };
                self.line(&head, definition);
            }
        }
    }

    fn nested_members(&self, parent: &Definition) -> Vec<&'a Definition> {
        let map: &'a DefMap = self.map;
        map.members_of(parent.id)
            .iter()
            .filter_map(|id| self.map.definition(*id))
            .filter(|member| self.is_nested(member))
            .collect()
    }

    /// The type a member is written for, as the path has it: `Counter` for `app.Counter::reset`, `u8` for a method
    /// that no type claimed. Empty for an impl block outside any type.
    fn receiver(&self, definition: &Definition) -> String {
        let segments = &definition.path.segments;
        match segments
            .len()
            .checked_sub(2)
            .and_then(|at| segments.get(at))
        {
            Some(segment) if segment.kind != SegmentKind::Package => segment.name.to_string(),
            _ => String::new(),
        }
    }

    fn line(&mut self, code: &str, definition: &Definition) {
        self.write(code, definition, "");
    }

    fn nested(&mut self, code: &str, definition: &Definition) {
        self.write(code, definition, "    ");
    }

    fn write(&mut self, code: &str, definition: &Definition, indent: &str) {
        let code = format!("{indent}{code}");
        let padding = COMMENT_COLUMN.saturating_sub(code.chars().count()).max(2);
        let _ = writeln!(
            self.out,
            "{code}{}// #{} {} :{}",
            " ".repeat(padding),
            definition.id.index,
            definition.path,
            definition.span.start.line,
        );
    }

    /// The names of every package and namespace, in a comment block at the end.
    fn names(&mut self) {
        let mut lines = vec![];
        for package in &self.map.packages {
            for namespace in [Namespace::Type, Namespace::Value] {
                let names = self.map.names_in(package.index, namespace);
                if names.is_empty() {
                    continue;
                }
                let names: Vec<&str> = names.iter().map(|name| &**name).collect();
                lines.push(format!(
                    "//   {} {}: {}",
                    package.folder.display(),
                    namespace,
                    names.join(", ")
                ));
            }
        }

        let _ = writeln!(self.out, "\n// names");
        for line in lines {
            let _ = writeln!(self.out, "{line}");
        }
    }
}

fn visibility_prefix(visibility: Visibility) -> &'static str {
    match visibility {
        Visibility::Private => "",
        Visibility::PubThis => "pub(this) ",
        Visibility::PubCrate => "pub(crate) ",
        Visibility::Pub => "pub ",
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
