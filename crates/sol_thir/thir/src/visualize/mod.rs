//! Dev tool: prints the THIR in sol syntax, on the shared writer of `utils::visualize`. A name that typeck
//! worked out (an alias, `This`) prints as what it stands for.

mod body;

use crate::Closure;
use std::collections::BTreeMap;

use ast::{AliasKind, ArrayKind};
use collect::DefId;
use resolve::Crates;
use utils::visualize::Writer;
use vocab::Ident;

use crate::{Exit, Field, Item, Signature, Thir, This, Type, TypeId, TypeTable};

/// Prints every item of the crate in definition order. `crates` names the definitions.
pub fn thir_to_code(thir: &Thir, crates: &Crates) -> String {
    let mut printer = Printer {
        crates,
        types: thir.types(),
        items: thir.items_by_def(),
        writer: Writer::new(),
        traits_of_impl: false,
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
        traits_of_impl: false,
    };
    for (def, body) in thir.bodies() {
        let Some(value) = body.value() else {
            continue;
        };
        printer.name(def);
        printer.write("() ");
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

/// The name of the type parameter that an `impl Trait` parameter declares.
const IMPL: &str = "impl";

struct Printer<'a> {
    crates: &'a Crates,
    types: &'a TypeTable,
    /// the typed items, to write what an associated function belongs to
    items: &'a BTreeMap<DefId, Item>,
    writer: Writer,
    /// write an `impl` parameter with its traits, as the source does, rather than as the type parameter it is
    traits_of_impl: bool,
}

impl Printer<'_> {
    fn write(&mut self, text: &str) {
        self.writer.write(text);
    }

    fn name(&mut self, def: DefId) {
        write_name(&mut self.writer, self.crates, def);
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
            Item::Function(signature) | Item::Closure(Closure { signature, .. }) => {
                self.signature(signature)
            }
            Item::Struct(declaration) => {
                self.write("struct ");
                self.name(def);
                self.generics(&declaration.generics);
                self.write("(");
                for (index, field) in declaration.fields.iter().enumerate() {
                    self.separator(index);
                    self.field(field);
                }
                self.write(")");
            }
            Item::Enum(enumeration) => {
                self.write("enum ");
                self.name(def);
                self.generics(&enumeration.generics);
                self.write("(");
                for (index, variant) in enumeration.variants.iter().enumerate() {
                    self.separator(index);
                    if variant.exit == Exit::Passes {
                        self.write("#[pass] ");
                    }
                    self.write(variant.name.as_str());
                    if variant.fields.is_empty() {
                        continue;
                    }
                    self.write("(");
                    for (index, field) in variant.fields.iter().enumerate() {
                        self.separator(index);
                        // the fields of a tuple-like variant have no name
                        if field
                            .name
                            .as_str()
                            .starts_with(|it: char| it.is_ascii_digit())
                        {
                            self.ty(field.r#type);
                        } else {
                            self.field(field);
                        }
                    }
                    self.write(")");
                }
                self.write(")");
            }
            Item::Alias(alias) => {
                self.write("type ");
                self.name(def);
                self.generics(&alias.generics);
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
        if self.traits_of_impl {
            let declared: Vec<Ident> = signature
                .generics
                .iter()
                .filter(|name| name.as_str() != IMPL)
                .cloned()
                .collect();
            self.generics(&declared);
        } else {
            self.generics(&signature.generics);
        }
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
            self.parameter_type(signature, parameter.r#type);
        }
        self.write(") ");
        self.ty(signature.return_type);
    }

    fn parameter_type(&mut self, signature: &Signature, id: TypeId) {
        if !self.traits_of_impl {
            return self.ty(id);
        }
        match self.types.get(id) {
            Type::Reference { mutable, inner } => {
                self.write(if mutable.is_mut() { "&mut " } else { "&" });
                self.parameter_type(signature, *inner);
            }
            Type::Parameter { index, name } if &**name == IMPL => {
                self.write(IMPL);
                let bounds = signature.bounds.get(*index as usize);
                let traits = bounds.into_iter().flat_map(|bounds| bounds.traits.iter());
                for (position, r#trait) in traits.enumerate() {
                    self.write(if position == 0 { " " } else { " + " });
                    self.name(*r#trait);
                }
            }
            _ => self.ty(id),
        }
    }

    fn generics(&mut self, generics: &[Ident]) {
        if generics.is_empty() {
            return;
        }
        self.write("<");
        for (index, name) in generics.iter().enumerate() {
            self.separator(index);
            self.write(name.as_str());
        }
        self.write(">");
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
        write_type(&mut self.writer, self.types, self.crates, id);
    }
}

/// The head of a function as sol writes it, for one whose types are those of `types`.
pub fn write_signature(
    writer: &mut Writer,
    types: &TypeTable,
    crates: &Crates,
    signature: &Signature,
) {
    let mut printer = Printer {
        crates,
        types,
        items: &BTreeMap::new(),
        writer: Writer::new(),
        traits_of_impl: true,
    };
    printer.signature(signature);
    writer.write(&printer.writer.finish());
}

/// The type `id` of `types` in sol syntax. The printer of the MIR writes types with it too.
pub fn write_type(writer: &mut Writer, types: &TypeTable, crates: &Crates, id: TypeId) {
    match types.get(id) {
        Type::Primitive(primitive) => writer.write(primitive.as_str()),
        Type::Limited { base, low, high } => {
            writer.write(base.as_str());
            writer.write(" limit ");
            writer.write(&format!("{low}..={high}"));
        }
        Type::Named { def, arguments } if types.dyn_array() == Some(*def) => {
            write_array_kind(writer, ArrayKind::Dynamic);
            for argument in arguments.iter() {
                write_type(writer, types, crates, *argument);
            }
        }
        Type::Named { def, arguments } => {
            write_name(writer, crates, *def);
            if !arguments.is_empty() {
                writer.write("<");
                for (index, argument) in arguments.iter().enumerate() {
                    if index != 0 {
                        writer.write(", ");
                    }
                    write_type(writer, types, crates, *argument);
                }
                writer.write(">");
            }
        }
        Type::Parameter { name, .. } => writer.write(name),
        Type::Reference { mutable, inner } => {
            writer.write(if mutable.is_mut() { "&mut " } else { "&" });
            write_type(writer, types, crates, *inner);
        }
        Type::Pointer(inner) => {
            writer.write("*");
            write_type(writer, types, crates, *inner);
        }
        Type::Tuple(items) => {
            writer.write("(");
            for (index, item) in items.iter().enumerate() {
                if index != 0 {
                    writer.write(", ");
                }
                write_type(writer, types, crates, *item);
            }
            writer.write(")");
        }
        Type::Array { kind, element } => {
            write_array_kind(writer, *kind);
            write_type(writer, types, crates, *element);
        }
        Type::Length(length) => writer.write_fmt(format_args!("{length}")),
        Type::Counted { length, element } => {
            writer.write("[");
            write_type(writer, types, crates, *length);
            writer.write("]");
            write_type(writer, types, crates, *element);
        }
        Type::Associated { base, associated } => {
            write_type(writer, types, crates, *base);
            writer.write(".");
            match crates.definition(*associated) {
                Some(definition) => writer.write(definition.name()),
                None => writer.write("<missing definition>"),
            }
        }
        Type::Opaque {
            function,
            associated,
            ..
        } => {
            writer.write("impl ");
            write_name(writer, crates, *function);
            for (index, (associated, r#type)) in associated.iter().enumerate() {
                writer.write(if index == 0 { "<" } else { ", " });
                write_name(writer, crates, *associated);
                writer.write(" = ");
                write_type(writer, types, crates, *r#type);
            }
            if !associated.is_empty() {
                writer.write(">");
            }
        }
        Type::Dyn {
            r#trait,
            associated,
        } => {
            writer.write("dyn ");
            write_name(writer, crates, *r#trait);
            for (index, (associated, r#type)) in associated.iter().enumerate() {
                writer.write(if index == 0 { "<" } else { ", " });
                write_name(writer, crates, *associated);
                writer.write(" = ");
                write_type(writer, types, crates, *r#type);
            }
            if !associated.is_empty() {
                writer.write(">");
            }
        }
        Type::Error => writer.write("<error>"),
    }
}

/// What the definition `def` is called.
pub fn write_name(writer: &mut Writer, crates: &Crates, def: DefId) {
    match crates.definition(def) {
        Some(definition) => writer.write(definition.name()),
        // a closure is named once its crate is checked
        None if def.is_nested() => writer.write("closure"),
        None => writer.write("<missing definition>"),
    }
}

fn write_array_kind(writer: &mut Writer, kind: ArrayKind) {
    match kind {
        ArrayKind::Fixed(length) => writer.write_fmt(format_args!("[{length}]")),
        // no type holds one: typeck has the number
        ArrayKind::Computed(_) => writer.write("[?]"),
        ArrayKind::Inferred => writer.write("[_]"),
        ArrayKind::NoLen => writer.write("[]"),
        ArrayKind::RefSlice => writer.write("[&]"),
        ArrayKind::MutRefSlice => writer.write("[&mut]"),
        ArrayKind::Dynamic => writer.write("[dyn]"),
        ArrayKind::Unsized => writer.write("[..]"),
    }
}
