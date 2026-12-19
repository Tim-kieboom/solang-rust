use crate::{
    Import, ImportRoot, ImportTarget,
    visualize::{Visualize, Visualizer, declaration::visibility},
};

impl Visualize for Import {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        visibility(v, self.visibility);
        v.write("import ");

        match &self.root {
            ImportRoot::Crate => v.write("crate"),
            ImportRoot::Local { up } => {
                for _ in 0..*up {
                    v.write("./");
                }
            }
            ImportRoot::External(name) => v.write(name.as_str()),
        }

        // a package import repeats its last segment as `Package { name }`, print it once
        for segment in self.segments.iter() {
            v.write(".");
            v.write(segment.as_str());
        }

        match &self.target {
            ImportTarget::Package { .. } => (),
            ImportTarget::Glob => v.write(".*"),
            ImportTarget::Items { items, this } => {
                v.write(".{");
                let mut first = true;
                if *this {
                    v.write("this");
                    first = false;
                }
                for item in items.iter() {
                    if !first {
                        v.write(", ");
                    }
                    first = false;
                    v.write(item.name.as_str());
                    if let Some(alias) = &item.alias {
                        v.write(" as ");
                        v.write(alias.as_str());
                    }
                }
                v.write("}");
            }
        }

        if let Some(alias) = &self.alias {
            v.write(" as ");
            v.write(alias.as_str());
        }
    }
}
