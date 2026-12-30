//! Dev tool: prints the layouts of a crate, on the shared writer of `utils::visualize`. A struct is written
//! with its fields where they are in memory, then every other type of the MIR.

use collect::DefId;
use mir::Mir;
use resolve::Crates;
use thir::{
    Item, Thir, Type, TypeId,
    visualize::{write_name, write_type},
};
use utils::visualize::Writer;

use crate::{CrateLayouts, Layout, program::is_nominal};

/// Prints the structs and `distinct` types of the crate in definition order and the other types in the order
/// they were met. `crates` names the definitions.
pub fn layout_to_code(layouts: &CrateLayouts, thir: &Thir, mir: &Mir, crates: &Crates) -> String {
    let mut printer = Printer {
        layouts,
        thir,
        mir,
        crates,
        writer: Writer::new(),
    };
    for (def, item) in thir.items() {
        printer.item(def, item);
    }
    for r#type in mir.types().ids() {
        printer.r#type(r#type);
    }
    printer.writer.finish()
}

struct Printer<'a> {
    layouts: &'a CrateLayouts,
    thir: &'a Thir,
    mir: &'a Mir,
    crates: &'a Crates,
    writer: Writer,
}

impl Printer<'_> {
    fn item(&mut self, def: DefId, item: &Item) {
        let Some(layout) = self.layouts.item(def) else {
            return;
        };
        match item {
            Item::Struct(structure) => {
                self.writer.write("struct ");
                write_name(&mut self.writer, self.crates, def);
                self.writer.write("(");
                self.size(layout);

                let mut fields: Vec<_> = structure.fields.iter().zip(&*layout.offsets).collect();
                fields.sort_by_key(|(_, offset)| **offset);
                self.writer.enter();
                for (field, offset) in fields {
                    self.writer.newline();
                    self.writer.write(field.name.as_str());
                    self.writer.write(" ");
                    self.write_type(field.r#type);
                    self.writer.write(",");
                    self.writer.comment(&offset.to_string());
                }
                self.writer.leave();
                self.writer.newline();
                self.writer.write(")");
            }
            Item::Enum(enumeration) => {
                self.writer.write("enum ");
                write_name(&mut self.writer, self.crates, def);
                self.writer.write("(");
                self.size(layout);
                self.writer.enter();
                for (variant, offsets) in enumeration.variants.iter().zip(&*layout.variants) {
                    self.writer.newline();
                    self.writer.write(variant.name.as_str());
                    if variant.fields.is_empty() {
                        self.writer.write(",");
                        continue;
                    }
                    self.writer.write("(");
                    for (index, field) in variant.fields.iter().enumerate() {
                        if index != 0 {
                            self.writer.write(", ");
                        }
                        self.write_type(field.r#type);
                    }
                    self.writer.write("),");
                    let offsets: Vec<_> = offsets.iter().map(u64::to_string).collect();
                    self.writer.comment(&offsets.join(", "));
                }
                self.writer.leave();
                self.writer.newline();
                self.writer.write(")");
            }
            Item::Alias(alias) if is_nominal(item) => {
                self.writer.write("type ");
                write_name(&mut self.writer, self.crates, def);
                self.writer.write(" := distinct ");
                self.write_type(alias.r#type);
                self.size(layout);
            }
            Item::Alias(_) | Item::Function(_) | Item::Global(_) | Item::Closure(_) => return,
        }
        self.writer.newline();
    }

    /// A type that is not an item of the crate, which is written above.
    fn r#type(&mut self, r#type: TypeId) {
        let Some(layout) = self.layouts.of(r#type) else {
            return;
        };
        if let Type::Named { def, .. } = self.mir.types().get(r#type)
            && self.thir.item(*def).is_some()
        {
            return;
        }
        self.write_type(r#type);
        if matches!(self.mir.types().get(r#type), Type::Tuple(_)) && !layout.offsets.is_empty() {
            let offsets: Vec<_> = layout.offsets.iter().map(u64::to_string).collect();
            let text = format!("{}, offsets {}", size_of(layout), offsets.join(", "));
            self.writer.comment(&text);
        } else {
            self.size(layout);
        }
        self.writer.newline();
    }

    fn write_type(&mut self, r#type: TypeId) {
        write_type(&mut self.writer, self.mir.types(), self.crates, r#type);
    }

    fn size(&mut self, layout: &Layout) {
        self.writer.comment(&size_of(layout));
    }
}

fn size_of(layout: &Layout) -> String {
    format!("size {}, align {}", layout.size, layout.align)
}
