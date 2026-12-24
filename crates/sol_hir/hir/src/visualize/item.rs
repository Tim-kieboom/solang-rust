use ast::{AliasKind, Constness, Semantics, ViewKind, Visibility};

use crate::{
    Alias, Enum, Function, FunctionKind, Generics, Global, Implementation, Item, ItemKind,
    Parameter, Struct, Trait, VariantShape,
    visualize::{Visualizer, write_visibility},
};

impl Visualizer<'_> {
    pub fn item(&mut self, item: &Item) {
        let name = self.definition_name(item.def);
        write_visibility(self, item.visibility);
        match &item.kind {
            ItemKind::Function(function) => self.function(function),
            ItemKind::Struct(declaration) => self.structure(&name, declaration),
            ItemKind::Enum(declaration) => self.enumeration(&name, declaration),
            ItemKind::Trait(declaration) => self.trait_declaration(&name, declaration),
            ItemKind::Alias(alias) => self.alias(&name, alias),
            ItemKind::Implementation(implementation) => self.implementation(implementation),
            ItemKind::Global(global) => self.global(&name, global),
            ItemKind::Error => {
                self.write(&name);
                self.write(" <error>");
            }
        }
        self.flush_note();
    }

    fn function(&mut self, function: &Function) {
        if function.asyncness.is_async() {
            self.write("async ");
        }
        if function.constness == Constness::Const {
            self.write("const ");
        }
        match &function.kind {
            FunctionKind::Normal => (),
            FunctionKind::Method { r#type, this } => {
                self.ty(r#type);
                self.write(".");
                let _ = this;
            }
            FunctionKind::Cast { r#type } => {
                self.ty(r#type);
                self.write("::This.");
            }
        }
        self.write(function.name.as_str());
        self.generics(&function.generics);
        self.parameters(&function.parameters);
        self.write(" ");
        self.ty(&function.return_type);
        for contract in function.contracts.iter() {
            self.newline();
            self.write(match contract.kind {
                ast::ContractKind::Requires => "requires ",
                ast::ContractKind::RequiresDebug => "requires.debug ",
                ast::ContractKind::Ensures => "ensures ",
            });
            self.inline_body(contract.condition);
        }
        if let Some(body) = function.body {
            self.write(" => ");
            self.inline_body(body);
        }
    }

    fn parameters(&mut self, parameters: &[Parameter]) {
        self.write("(");
        for (index, parameter) in parameters.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            if parameter.mutable.is_mut() {
                self.write("mut ");
            }
            self.write(parameter.name.as_str());
            self.write(" ");
            self.ty(&parameter.r#type);
            if let Some(default) = parameter.default {
                self.write(" = ");
                self.inline_body(default);
            }
        }
        self.write(")");
    }

    /// `<'a, T: A + B>`, nothing when there are none
    fn generics(&mut self, generics: &Generics) {
        if generics.lifetimes.is_empty() && generics.parameters.is_empty() {
            return;
        }
        self.write("<");
        let mut first = true;
        for parameter in generics.lifetimes.iter() {
            if !first {
                self.write(", ");
            }
            first = false;
            self.lifetime(&parameter.lifetime);
            for (index, outlived) in parameter.outlives.iter().enumerate() {
                self.write(if index == 0 { ": " } else { " + " });
                self.lifetime(outlived);
            }
        }
        for parameter in generics.parameters.iter() {
            if !first {
                self.write(", ");
            }
            first = false;
            self.write(parameter.name.as_str());
            for (index, bound) in parameter.bounds.iter().enumerate() {
                self.write(if index == 0 { ": " } else { " + " });
                self.ty(bound);
            }
            if let Some(default) = &parameter.default {
                self.write(" = ");
                self.ty(default);
            }
        }
        self.write(">");
    }

    fn structure(&mut self, name: &str, declaration: &Struct) {
        self.type_head("struct", declaration.semantics, name, declaration.view);
        self.generics(&declaration.generics);
        self.write("(");
        for (index, field) in declaration.fields.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            if field.visibility != Visibility::Private {
                write_visibility(self, field.visibility);
            }
            self.write(field.name.as_str());
            self.write(" ");
            self.ty(&field.r#type);
            if let Some(default) = field.default {
                self.write(" = ");
                self.inline_body(default);
            }
        }
        self.write(")");
    }

    fn enumeration(&mut self, name: &str, declaration: &Enum) {
        self.type_head("enum", declaration.semantics, name, declaration.view);
        self.generics(&declaration.generics);
        if let Some(representation) = &declaration.representation {
            self.write(" as ");
            self.ty(representation);
        }
        self.write(" ");
        self.braces(|v| {
            for (index, variant) in declaration.variants.iter().enumerate() {
                if index != 0 {
                    v.newline();
                }
                v.write(variant.name.as_str());
                match &variant.shape {
                    VariantShape::Unit => (),
                    VariantShape::Tuple(items) => {
                        v.write("(");
                        for (index, item) in items.iter().enumerate() {
                            if index != 0 {
                                v.write(", ");
                            }
                            v.ty(&item.r#type);
                        }
                        v.write(")");
                    }
                    VariantShape::Named(fields) => {
                        v.write("(");
                        for (index, field) in fields.iter().enumerate() {
                            if index != 0 {
                                v.write(", ");
                            }
                            v.write(field.name.as_str());
                            v.write(" ");
                            v.ty(&field.r#type);
                        }
                        v.write(")");
                    }
                }
                if let Some(discriminant) = variant.discriminant {
                    v.write(" = ");
                    v.inline_body(discriminant);
                }
                v.write(",");
            }
        });
    }

    fn trait_declaration(&mut self, name: &str, declaration: &Trait) {
        self.write("trait ");
        self.write(name);
        self.generics(&declaration.generics);
        for (index, supertrait) in declaration.supertraits.iter().enumerate() {
            self.write(if index == 0 { ": " } else { " + " });
            self.ty(supertrait);
        }
        self.write(" ");
        self.braces(|v| {
            for (index, method) in declaration.methods.iter().enumerate() {
                if index != 0 {
                    v.newline();
                }
                match v.hir.item(*method) {
                    Some(item) => v.item(item),
                    None => {
                        let name = v.definition_name(*method);
                        v.write(&name);
                    }
                }
            }
        });
    }

    fn alias(&mut self, name: &str, alias: &Alias) {
        self.write("type ");
        self.write(name);
        self.generics(&alias.generics);
        if alias.view == ViewKind::View {
            self.write("&");
        }
        self.write(" := ");
        if alias.alias == AliasKind::Distinct {
            self.write("distinct ");
        }
        self.ty(&alias.r#type);
        if let Some(limit) = alias.limit {
            self.write(" limit ");
            self.inline_body(limit);
        }
    }

    fn implementation(&mut self, implementation: &Implementation) {
        self.ty(&implementation.receiver);
        self.write("::impl");
        if implementation.constness == Constness::Const {
            self.write(" const");
        }
        self.write(" ");
        for (index, tr) in implementation.traits.iter().enumerate() {
            if index != 0 {
                self.write(" + ");
            }
            self.ty(tr);
        }
        self.write(" ");
        self.braces(|v| {
            for associated in implementation.associated_types.iter() {
                v.write("type ");
                v.write(associated.name.as_str());
                v.write(" := ");
                v.ty(&associated.r#type);
                v.newline();
            }
            for (index, member) in implementation.members.iter().enumerate() {
                if index != 0 {
                    v.newline();
                }
                match v.hir.item(*member) {
                    Some(item) => v.item(item),
                    None => {
                        let name = v.definition_name(*member);
                        v.write(&name);
                    }
                }
            }
        });
    }

    fn global(&mut self, name: &str, global: &Global) {
        if global.mutable.is_mut() {
            self.write("mut ");
        }
        self.write(name);
        if let Some(r#type) = &global.r#type {
            self.write(" ");
            self.ty(r#type);
        }
        self.write(" := ");
        self.inline_body(global.value);
    }

    fn type_head(&mut self, keyword: &str, semantics: Semantics, name: &str, view: ViewKind) {
        if semantics == Semantics::Shared {
            self.write("shared ");
        }
        self.write(keyword);
        self.write(" ");
        self.write(name);
        if view == ViewKind::View {
            self.write("&");
        }
    }
}
