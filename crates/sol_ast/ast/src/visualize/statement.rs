use utils::collections::array::Arr;

use crate::{
    Declare, DeclareKind, DeclarePattern, ExternBlock, Safety, Statement, StatementKind,
    TypeModifier, Visibility,
    visualize::{Visualize, Visualizer, declaration::visibility},
};

impl Visualize<Visualizer<'_>> for Statement {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        // exhaustive on purpose: a new `StatementKind` must be handled here
        match &self.kind {
            StatementKind::MemberType { owner, item, .. } => {
                v.ty(owner);
                v.write("::{ ");
                v.statement(*item);
                v.write(" }");
            }
            // imports are printed from `File::imports`
            StatementKind::Import => (),
            StatementKind::BodyImport(imports) => {
                for (index, import) in imports.iter().enumerate() {
                    if index != 0 {
                        v.newline();
                    }
                    import.visualize(v);
                }
            }
            StatementKind::Expression {
                value,
                ends_semicolon,
            } => {
                v.expression(*value);
                if *ends_semicolon {
                    v.write(";");
                }
            }
            StatementKind::Function(id) => v.function(*id),
            StatementKind::Declare(declare) => declare.visualize(v),
            StatementKind::Assign {
                left,
                operator,
                right,
            } => {
                v.expression(*left);
                v.write(" ");
                v.write(operator.as_str());
                v.write(" ");
                v.expression(*right);
            }
            StatementKind::Return { value } => {
                v.write("return");
                if let Some(value) = value {
                    v.write(" ");
                    v.expression(*value);
                }
            }
            StatementKind::Struct(node) => node.visualize(v),
            StatementKind::Enum(node) => node.visualize(v),
            StatementKind::Trait(node) => node.visualize(v),
            StatementKind::TypeAlias(node) => node.visualize(v),
            StatementKind::Impl(node) => node.visualize(v),
            StatementKind::ExternBlock(node) => node.visualize(v),
        }
    }
}

impl Visualize<Visualizer<'_>> for ExternBlock {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        v.write("extern \"C\" (");
        if self.functions.is_empty() {
            v.write(")");
            return;
        }

        v.indented(|v| {
            for function in self.functions.iter() {
                v.newline();
                // `unsafe` stands between the visibility and the name
                let mut signature = (*function.signature).clone();
                v.attributes(&signature.attributes);
                visibility(v, signature.visibility);
                signature.attributes = Arr::new();
                signature.visibility = Visibility::Private;
                if function.foreign.safety == Safety::Unsafe {
                    v.write("unsafe ");
                }
                v.signature(&signature, false);
            }
        });
        v.newline();
        v.write(")");
    }
}

impl Visualize<Visualizer<'_>> for Declare {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        visibility(v, self.visibility);

        // exhaustive on purpose
        match self.pattern.modifier {
            TypeModifier::Mut => v.write("mut "),
            TypeModifier::Comptime => v.write("const "),
            TypeModifier::Immut => (),
        }

        self.pattern.visualize(v);
        if let Some(ty) = &self.pattern.ty {
            v.write(" ");
            v.ty(ty);
        }

        v.write(" := ");
        v.expression(self.right);
    }
}

impl Visualize<Visualizer<'_>> for DeclarePattern {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        // exhaustive on purpose
        match &self.kind {
            DeclareKind::Discard => v.write("_"),
            DeclareKind::Variable(name) => v.write(name.as_str()),
            DeclareKind::Tuple(items) => {
                v.write("(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        v.write(", ");
                    }
                    pattern_item(v, item);
                }
                v.write(")");
            }
            DeclareKind::Constructor {
                name,
                generics,
                fields,
                rest,
            } => {
                v.write(name.as_str());
                v.type_arguments(generics);
                field_patterns(v, fields, *rest);
            }
            DeclareKind::NamedTuple { fields, rest } => field_patterns(v, fields, *rest),
        }
    }
}

/// `mut name` / `name` / a nested pattern, with its modifier and type.
pub(super) fn pattern_item(v: &mut Visualizer<'_>, item: &DeclarePattern) {
    match item.modifier {
        TypeModifier::Mut => v.write("mut "),
        TypeModifier::Comptime => v.write("const "),
        TypeModifier::Immut => (),
    }
    item.visualize(v);
    if let Some(ty) = &item.ty {
        v.write(" ");
        v.ty(ty);
    }
}

/// `(a, name:, other: pattern, ..)`
fn field_patterns(v: &mut Visualizer<'_>, fields: &[crate::FieldPattern], rest: crate::RestMarker) {
    v.write("(");
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            v.write(", ");
        }
        if let Some(name) = &field.name {
            v.write(name.as_str());
            v.write(":");
            if field.pattern.is_some() {
                v.write(" ");
            }
        }
        if let Some(pattern) = &field.pattern {
            pattern_item(v, pattern);
        }
    }
    if rest.is_present() {
        v.write(if fields.is_empty() { ".." } else { ", .." });
    }
    v.write(")");
}
