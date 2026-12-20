use super::Printer;
use crate::Namespace;

impl Printer<'_> {
    /// The names of every package and namespace, in a comment block at the end.
    pub(super) fn names(&mut self) {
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

        self.newline();
        self.write("// names");
        self.newline();
        for line in lines {
            self.write(&line);
            self.newline();
        }
    }
}
