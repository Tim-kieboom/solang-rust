//! Dev tool: prints the THIR in sol syntax, on the shared writer of `utils::visualize`. A name that typeck
//! worked out (an alias, `This`) prints as what it stands for.

mod body;

use std::collections::BTreeMap;

use ast::{AliasKind, ArrayKind};
use collect::DefId;
use resolve::Crates;
use utils::visualize::Writer;

use crate::{Field, Item, Signature, Thir, This, Type, TypeId, TypeTable};

/// Prints every item of the crate in definition order. `crates` names the definitions.
pub fn thir_to_code(thir: &Thir, crates: &Crates) -> String {
    let mut printer = Printer {
        crates,
        types: thir.types(),
        items: thir.items_by_def(),
        writer: Writer::new(),
    };
    for (def, item) in thir.items() {
        printer.item(def, item);
        printer.writer.newline();
    }
    printer.writer.finish()
}

/// Prints every typed body of the crate in definition order, as `name => value`, then every default value as
/// `owner.name = value`.
pub fn bodies_to_code(thir: &Thir, crates: &Crates) -> String {
    let mut printer = Printer {
        crates,
        types: thir.types(),
        items: thir.items_by_def(),
        writer: Writer::new(),
    };
    for (def, body) in thir.bodies() {
        let Some(value) = body.value() else {
            continue;
        };
        printer.name(def);
        printer.write(" => ");
        printer.expression(body, value);
        printer.writer.newline();
    }
    for (def, position, body) in thir.defaults() {
        let Some(value) = body.value() else {
            continue;
        };
        printer.name(def);
        printer.write(".");
        printer.parameter_name(def, position);
        printer.write(" = ");
        printer.expression(body, value);
        printer.writer.newline();
    }
    printer.writer.finish()
}

struct Printer<'a> {
    crates: &'a Crates,
    types: &'a TypeTable,
    /// the typed items, to write what an associated function belongs to
    items: &'a BTreeMap<DefId, Item>,
    writer: Writer,
}

impl Printer<'_> {
    fn write(&mut self, text: &str) {
        self.writer.write(text);
    }

    fn name(&mut self, def: DefId) {
        match self.crates.definition(def) {
            Some(definition) => self.writer.write(definition.name()),
            None => self.write("<missing definition>"),
        }
    }

    /// The name of the parameter or field at `position` of `def`.
    fn parameter_name(&mut self, def: DefId, position: usize) {
        let name = match self.items.get(&def) {
            Some(Item::Function(signature)) => signature
                .parameters
                .get(position)
                .map(|parameter| &parameter.name),
            Some(Item::Struct(declaration)) => {
                declaration.fields.get(position).map(|field| &field.name)
            }
            _ => None,
        };
        if let Some(name) = name {
            self.writer.write(name.as_str());
        }
    }

    fn item(&mut self, def: DefId, item: &Item) {
        match item {
            Item::Function(signature) => self.signature(signature),
            Item::Struct(declaration) => {
                self.write("struct ");
                self.name(def);
                self.write("(");
                for (index, field) in declaration.fields.iter().enumerate() {
                    self.separator(index);
                    self.field(field);
                }
                self.write(")");
            }
            Item::Alias(alias) => {
                self.write("type ");
                self.name(def);
                self.write(" := ");
                if alias.alias == AliasKind::Distinct {
                    self.write("distinct ");
                }
                self.ty(alias.r#type);
            }
            Item::Global(r#type) => {
                self.write("const ");
                self.name(def);
                self.write(" ");
                self.ty(*r#type);
            }
        }
    }

    fn field(&mut self, field: &Field) {
        self.write(field.name.as_str());
        self.write(" ");
        self.ty(field.r#type);
    }

    fn signature(&mut self, signature: &Signature) {
        if let Some(receiver) = &signature.receiver {
            self.ty(*receiver);
            self.write("::");
        }
        self.write(signature.name.as_str());
        self.write("(");
        if let Some(this) = &signature.this {
            self.this(this);
        }
        let first = usize::from(signature.this.is_some());
        for (index, parameter) in signature.parameters.iter().enumerate() {
            self.separator(first + index);
            if parameter.mutable.is_mut() {
                self.write("mut ");
            }
            self.write(parameter.name.as_str());
            self.write(" ");
            self.ty(parameter.r#type);
        }
        self.write(") ");
        self.ty(signature.return_type);
    }

    fn this(&mut self, this: &This) {
        if let Type::Reference { mutable, .. } = self.types.get(this.r#type) {
            self.write(if mutable.is_mut() { "&mut " } else { "&" });
        } else if this.mutable.is_mut() {
            self.write("mut ");
        }
        self.write("this");
    }

    /// `, ` before every element of a list but the first.
    fn separator(&mut self, index: usize) {
        if index != 0 {
            self.write(", ");
        }
    }

    fn ty(&mut self, id: TypeId) {
        let types = self.types;
        match types.get(id) {
            Type::Primitive(primitive) => self.write(primitive.as_str()),
            Type::Named(def) => self.name(*def),
            Type::Reference { mutable, inner } => {
                self.write(if mutable.is_mut() { "&mut " } else { "&" });
                self.ty(*inner);
            }
            Type::Pointer(inner) => {
                self.write("*");
                self.ty(*inner);
            }
            Type::Tuple(items) => {
                self.write("(");
                for (index, item) in items.iter().enumerate() {
                    self.separator(index);
                    self.ty(*item);
                }
                self.write(")");
            }
            Type::Array { kind, element } => {
                self.array_kind(*kind);
                self.ty(*element);
            }
            Type::Error => self.write("<error>"),
        }
    }

    fn array_kind(&mut self, kind: ArrayKind) {
        match kind {
            ArrayKind::Fixed(length) => self.writer.write_fmt(format_args!("[{length}]")),
            ArrayKind::Inferred => self.write("[_]"),
            ArrayKind::NoLen => self.write("[]"),
            ArrayKind::RefSlice => self.write("[&]"),
            ArrayKind::MutRefSlice => self.write("[&mut]"),
            ArrayKind::Dynamic => self.write("[dyn]"),
            ArrayKind::Unsized => self.write("[..]"),
        }
    }
}
