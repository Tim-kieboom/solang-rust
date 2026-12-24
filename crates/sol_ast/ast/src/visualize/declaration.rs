use crate::{
    Constness, EnumDeclaration, FunctionKind, Generic, ImplDeclaration, Invariant, InvariantKind,
    Lifetime, LifetimeParameter, StructDeclaration, TraitDeclaration, TypeAliasDeclaration,
    TypeNode, UnionDeclaration, VariantKind, ViewKind, Visibility,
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

/// `&` or `&['a, 'b: 'a]` after the name of a view type, nothing for any other type.
pub(super) fn view_marker(v: &mut Visualizer<'_>, view: ViewKind, lifetimes: &[LifetimeParameter]) {
    if !view.is_view() {
        return;
    }

    v.write("&");
    if lifetimes.is_empty() {
        return;
    }

    v.write("[");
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
    v.write("]");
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
        if self.semantics == crate::Semantics::Shared {
            v.write("shared ");
        }
        v.write("struct ");
        v.write(self.name.as_str());
        generics(v, &[], &self.generics);
        view_marker(v, self.view, &self.lifetimes);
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
        declaration_tail(v, &self.holds, &self.invariants);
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
                        for (index, item) in types.iter().enumerate() {
                            if index != 0 {
                                v.write(", ");
                            }
                            v.inline_attributes(&item.attributes);
                            v.ty(&item.ty);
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

/// ` holds fs, clock` and one `invariant` line each, after the `)` of a struct or enum.
fn declaration_tail(v: &mut Visualizer<'_>, holds: &[vocab::Ident], invariants: &[Invariant]) {
    for (index, kind) in holds.iter().enumerate() {
        v.write(if index == 0 { " holds " } else { ", " });
        v.write(kind.as_str());
    }

    v.indented(|v| {
        for invariant in invariants {
            v.newline();
            v.write(if invariant.kind == InvariantKind::TestOnly {
                "invariant.test "
            } else {
                "invariant "
            });
            v.expression(invariant.condition);
        }
    });
}

impl Visualize<Visualizer<'_>> for EnumDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        visibility(v, self.visibility);
        if self.semantics == crate::Semantics::Shared {
            v.write("shared ");
        }
        v.write("enum ");
        v.write(self.name.as_str());
        generics(v, &[], &self.generics);
        view_marker(v, self.view, &self.lifetimes);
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
                match &variant.kind {
                    VariantKind::Unit => (),
                    VariantKind::Tuple(types) => {
                        v.write("(");
                        for (index, item) in types.iter().enumerate() {
                            if index != 0 {
                                v.write(", ");
                            }
                            v.inline_attributes(&item.attributes);
                            v.ty(&item.ty);
                        }
                        v.write(")");
                    }
                    VariantKind::Named(fields) => {
                        v.write("(");
                        for (index, field) in fields.iter().enumerate() {
                            if index != 0 {
                                v.write(", ");
                            }
                            v.write(field.name.as_str());
                            v.write(" ");
                            v.ty(&field.ty);
                        }
                        v.write(")");
                    }
                }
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
        declaration_tail(v, &self.holds, &self.invariants);
    }
}

impl Visualize<Visualizer<'_>> for TraitDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        visibility(v, self.visibility);
        v.write("trait ");
        v.write(self.name.as_str());
        generics(v, &[], &self.generics);
        for (index, supertrait) in self.supertraits.iter().enumerate() {
            v.write(if index == 0 { ": " } else { " + " });
            v.ty(supertrait);
        }
        if self.associated_types.is_empty() && self.methods.is_empty() && self.laws.is_empty() {
            v.write(" {}");
            return;
        }

        v.write(" ");
        v.braces(|v| {
            for (index, associated) in self.associated_types.iter().enumerate() {
                if index != 0 {
                    v.newline();
                }

                v.write("type ");
                v.write(associated.name.as_str());
                for (index, bound) in associated.bounds.iter().enumerate() {
                    v.write(if index == 0 { ": " } else { " + " });
                    v.ty(bound);
                }
                if let Some(default) = &associated.default {
                    v.write(" := ");
                    v.ty(default);
                }
            }

            for (index, method) in self.methods.iter().enumerate() {
                if index != 0 || !self.associated_types.is_empty() {
                    v.newline();
                }

                v.signature(&method.signature, false);
                if matches!(method.signature.kind, FunctionKind::Constant) {
                    if let Some(body) = method.body {
                        v.constant_value(body);
                    }
                } else if let Some(body) = method.body {
                    v.before_body(&method.signature.contracts);
                    v.body(body);
                } else {
                    v.contract_lines(&method.signature.contracts);
                }
            }

            for (index, law) in self.laws.iter().enumerate() {
                if index != 0 || !self.methods.is_empty() || !self.associated_types.is_empty() {
                    v.newline();
                }

                v.write("law ");
                v.write(law.name.as_str());
                v.write("(");
                for (index, parameter) in law.parameters.iter().enumerate() {
                    if index != 0 {
                        v.write(", ");
                    }
                    parameter.visualize(v);
                }
                v.write(") ");
                v.body(law.body);
            }
        });
    }
}

impl Visualize<Visualizer<'_>> for TypeAliasDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        visibility(v, self.visibility);
        v.write("type ");
        v.write(self.name.as_str());
        generics(v, &[], &self.generics);
        view_marker(v, self.view, &self.lifetimes);
        v.write(" := ");
        if self.alias.is_distinct() {
            v.write("distinct ");
        }

        v.ty(&self.ty);
        if let Some(limit) = self.limit {
            v.write(" limit ");
            v.expression(limit);
        }
    }
}

impl Visualize<Visualizer<'_>> for ImplDeclaration {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        v.ty(&self.receiver);
        v.write("::impl");
        generics(v, &[], &self.generics);
        if self.constness == Constness::Const {
            v.write(" const");
        }

        if self.traits.len() == 1 {
            v.write(" ");
            v.ty(&self.traits[0]);
        } else {
            v.write("(");
            for (index, ty) in self.traits.iter().enumerate() {
                if index != 0 {
                    v.write(", ");
                }
                v.ty(ty);
            }
            v.write(")");
        }

        if self.associated_types.is_empty() && self.members.is_empty() {
            v.write(" {}");
            return;
        }

        v.write(" ");
        v.braces(|v| {
            for associated in self.associated_types.iter() {
                v.write("type ");
                v.write(associated.name.as_str());
                v.write(" := ");
                v.ty(&associated.ty);
                v.newline();
            }
            v.print_statements(self.members.iter().copied());
        });
    }
}
