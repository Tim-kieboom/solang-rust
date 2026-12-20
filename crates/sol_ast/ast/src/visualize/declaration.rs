use crate::{
    EnumDeclaration, Generic, Lifetime, LifetimeParameter, StructDeclaration, TraitDeclaration,
    TypeNode, UnionDeclaration, VariantKind, Visibility,
    visualize::{Visualize, Visualizer, Writer},
};

/// `pub `, `pub(crate) ` or `pub(this) `, nothing for private.
pub fn visibility(writer: &mut Writer, visibility: Visibility) {
    match visibility {
        Visibility::Private => (),
        Visibility::Pub => writer.write("pub "),
        Visibility::PubCrate => writer.write("pub(crate) "),
        Visibility::PubThis => writer.write("pub(this) "),
    }
}

/// `<'a, 'b: 'a, T: A + 'a>`: lifetimes first, nothing when both lists are empty.
pub(super) fn generics(
    v: &mut Visualizer<'_>,
    lifetimes: &[LifetimeParameter],
    generics: &[Generic],
) {
    if lifetimes.is_empty() && generics.is_empty() {
        return;
    }

    v.write("<");
    for (index, parameter) in lifetimes.iter().enumerate() {
        if index != 0 {
            v.write(", ");
        }

        parameter.lifetime.visualize(v);
        for (position, outlived) in parameter.outlives.iter().enumerate() {
            v.write(if position == 0 { ": " } else { " + " });
            outlived.visualize(v);
        }
    }

    for (index, generic) in generics.iter().enumerate() {
        if index != 0 || !lifetimes.is_empty() {
            v.write(", ");
        }

        generic.visualize(v);
    }
    v.write(">");
}

impl Visualizer<'_> {
    /// `: A + B + 'a` after a generic name, nothing without bounds.
    pub(super) fn bounds(&mut self, types: &[TypeNode], lifetimes: &[Lifetime]) {
        let mut first = true;
        for bound in types {
            self.write(if first { ": " } else { " + " });
            first = false;
            self.ty(bound);
        }

        for lifetime in lifetimes {
            self.write(if first { ": " } else { " + " });
            first = false;
            lifetime.visualize(self);
        }
    }
}

impl Visualize<Visualizer<'_>> for StructDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        visibility(v, self.visibility);
        v.write("struct ");
        v.write(self.name.as_str());
        generics(v, &self.lifetimes, &self.generics);
        v.write("(");
        v.indented(|v| {
            for field in self.fields.iter() {
                v.newline();
                v.attributes(&field.attributes);
                visibility(v, field.visibility);
                match field.write_visibility {
                    Visibility::Private => (),
                    Visibility::PubCrate => v.write("mut(crate) "),
                    Visibility::PubThis => v.write("mut(this) "),
                    Visibility::Pub => v.write("mut "),
                }

                v.write(field.name.as_str());
                v.write(" ");
                v.ty(&field.ty);
                if let Some(default) = field.default {
                    v.write(" = ");
                    v.expression(default);
                }
                v.write(",");
            }
        });
        if !self.fields.is_empty() {
            v.newline();
        }
        v.write(")");
    }
}

impl Visualize<Visualizer<'_>> for UnionDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        visibility(v, self.visibility);
        v.write("union ");
        v.write(self.name.as_str());
        v.write("(");
        v.indented(|v| {
            for variant in self.variants.iter() {
                v.newline();
                v.attributes(&variant.attributes);
                v.write(variant.name.as_str());
                match &variant.kind {
                    VariantKind::Unit => (),
                    VariantKind::Tuple(types) => {
                        v.write("(");
                        for (index, ty) in types.iter().enumerate() {
                            if index != 0 {
                                v.write(", ");
                            }
                            v.ty(ty);
                        }
                        v.write(")");
                    }
                    VariantKind::Named(fields) => {
                        v.write("{");
                        for (index, field) in fields.iter().enumerate() {
                            if index != 0 {
                                v.write(", ");
                            }
                            v.write(field.name.as_str());
                            v.write(" ");
                            v.ty(&field.ty);
                        }
                        v.write("}");
                    }
                }
                v.write(",");
            }
        });
        if !self.variants.is_empty() {
            v.newline();
        }
        v.write(")");
    }
}

impl Visualize<Visualizer<'_>> for EnumDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        visibility(v, self.visibility);
        v.write("enum ");
        v.write(self.name.as_str());
        // `enum Color as u8 (` but `enum Mode(`, like `struct Name(`
        if let Some(representation) = &self.representation {
            v.write(" as ");
            v.ty(representation);
            v.write(" ");
        }

        v.write("(");
        v.indented(|v| {
            for variant in self.variants.iter() {
                v.newline();
                v.attributes(&variant.attributes);
                v.write(variant.name.as_str());
                if let Some(value) = variant.value {
                    v.write(" = ");
                    v.expression(value);
                }
                v.write(",");
            }
        });
        if !self.variants.is_empty() {
            v.newline();
        }
        v.write(")");
    }
}

impl Visualize<Visualizer<'_>> for TraitDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        visibility(v, self.visibility);
        v.write("trait ");
        v.write(self.name.as_str());
        if self.methods.is_empty() {
            v.write(" {}");
            return;
        }

        v.write(" ");
        v.braces(|v| {
            for (index, method) in self.methods.iter().enumerate() {
                if index != 0 {
                    v.newline();
                }

                v.signature(&method.signature, false);
                if let Some(body) = method.body {
                    v.write(" ");
                    v.body(body);
                }
            }
        });
    }
}
