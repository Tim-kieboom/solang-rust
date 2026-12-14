use crate::{
    EnumDeclaration, Generic, StructDeclaration, TraitDeclaration, UnionDeclaration, VariantKind,
    Visibility,
    visualize::{Visualize, Visualizer},
};

fn visibility(v: &mut Visualizer<'_>, visibility: Visibility) {
    match visibility {
        Visibility::Private => (),
        Visibility::Pub => v.write("pub "),
        Visibility::PubCrate => v.write("pub(crate) "),
        Visibility::PubSuper => v.write("pub(super) "),
        Visibility::PubThis => v.write("pub(this) "),
    }
}

pub(super) fn generics(v: &mut Visualizer<'_>, generics: &[Generic]) {
    if generics.is_empty() {
        return;
    }

    v.write("<");
    for (index, generic) in generics.iter().enumerate() {
        if index != 0 {
            v.write(", ");
        }

        v.write(generic.name.as_str());
        for (position, bound) in generic.bounds.iter().enumerate() {
            v.write(if position == 0 { ": " } else { " + " });
            v.ty(bound);
        }
    }
    v.write(">");
}

impl Visualize for StructDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        visibility(v, self.visibility);
        v.write("struct ");
        v.write(self.name.as_str());
        generics(v, &self.generics);
        v.write("(");
        v.indented(|v| {
            for field in self.fields.iter() {
                v.newline();
                visibility(v, field.visibility);
                match field.write_visibility {
                    Visibility::Private => (),
                    Visibility::PubCrate => v.write("mut(crate) "),
                    Visibility::PubSuper => v.write("mut(super) "),
                    Visibility::Pub | Visibility::PubThis => v.write("mut "),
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

impl Visualize for UnionDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        visibility(v, self.visibility);
        v.write("union ");
        v.write(self.name.as_str());
        v.write("(");
        v.indented(|v| {
            for variant in self.variants.iter() {
                v.newline();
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

impl Visualize for EnumDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        visibility(v, self.visibility);
        v.write("enum ");
        v.write(self.name.as_str());
        if let Some(representation) = &self.representation {
            v.write(" as ");
            v.ty(representation);
        }

        v.write(" (");
        v.indented(|v| {
            for variant in self.variants.iter() {
                v.newline();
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

impl Visualize for TraitDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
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
