use crate::{
    Import, ImportRoot, ImportTarget,
    visualize::{Visualize, Visualizer, Writer, declaration::visibility},
};

impl Visualize<Visualizer<'_>> for Import {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        write_import(v, self);
    }
}

/// An import as it is written, with the groups spelled out: `pub import crate.net.{this, Tcp as T}`. It needs the
/// writer alone, so everything that holds imports prints them the same way.
pub fn write_import(writer: &mut Writer, import: &Import) {
    visibility(writer, import.visibility);
    writer.write("import ");

    match &import.root {
        ImportRoot::Crate => writer.write("crate"),
        ImportRoot::Local { up } => {
            for _ in 0..*up {
                writer.write("./");
            }
        }
        ImportRoot::External(name) => writer.write(name.as_str()),
    }

    // a package import repeats its last segment as `Package { name }`, print it once
    for segment in import.segments.iter() {
        writer.write(".");
        writer.write(segment.as_str());
    }

    match &import.target {
        ImportTarget::Package { .. } => (),
        ImportTarget::Glob => writer.write(".*"),
        ImportTarget::Items { items, this } => {
            writer.write(".{");
            let mut first = true;
            if *this {
                writer.write("this");
                first = false;
            }
            for item in items.iter() {
                if !first {
                    writer.write(", ");
                }
                first = false;
                writer.write(item.name.as_str());
                if let Some(alias) = &item.alias {
                    writer.write(" as ");
                    writer.write(alias.as_str());
                }
            }
            writer.write("}");
        }
    }

    if let Some(alias) = &import.alias {
        writer.write(" as ");
        writer.write(alias.as_str());
    }
}
