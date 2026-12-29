use ast::{
    AliasKind, Constness, LifetimeParameter, ParameterThis, Safety, Semantics, ThisType, ViewKind,
    Visibility,
};
use collect::DefId;

use crate::{
    Alias, BodyId, Enum, Function, FunctionKind, Generics, Global, Implementation, Item, ItemKind,
    Parameter, Struct, Trait, VariantShape,
    visualize::{Visualizer, write_visibility},
};

/// Where a function is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outer {
    /// at the top of a file: a method names its receiver type
    None,
    /// in a trait or impl block
    Block,
}

impl Visualizer<'_> {
    pub fn item(&mut self, item: &Item) {
        let name = self.definition_name(item.def);
        write_visibility(self, item.visibility);
        match &item.kind {
            ItemKind::Function(function) => self.function(function, Outer::None),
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

    /// A type, method or impl declared inside a body.
    pub(super) fn local_item(&mut self, def: DefId) {
        match self.hir.item(def) {
            Some(item) => self.item(item),
            None => self.write("<missing item>"),
        }
    }

    /// A function declared inside a body.
    pub(super) fn nested(&mut self, id: BodyId) {
        match self.hir.nested(id) {
            Some(function) => self.function(function, Outer::None),
            None => self.write("<missing function>"),
        }
    }

    /// `outer` is how the function is written in a trait or impl: without its receiver type.
    fn function(&mut self, function: &Function, outer: Outer) {
        if let Some(foreign) = &function.foreign {
            self.write("extern \"C\" ");
            if foreign.safety == Safety::Unsafe {
                self.write("unsafe ");
            }
        }
        if function.safety == Safety::Unsafe {
            self.write("unsafe ");
        }
        if function.asyncness.is_async() {
            self.write("async ");
        }
        if function.constness == Constness::Const {
            self.write("const ");
        }
        if matches!(function.kind, FunctionKind::Constant) {
            self.write("const ");
            self.write(function.name.as_str());
            self.write(" ");
            self.ty(&function.return_type);
            if let Some(body) = function.body {
                self.write(" => ");
                self.inline_body(body);
            }
            return;
        }
        let head = function.generics.from_head;
        let this = match &function.kind {
            FunctionKind::Normal => None,
            FunctionKind::Method { r#type, this } => {
                if outer == Outer::None {
                    self.ty(r#type);
                    self.write("::");
                }
                if function.constant {
                    self.write("const ");
                    self.write(function.name.as_str());
                    self.write(" ");
                    self.ty(&function.return_type);
                    if let Some(body) = function.body {
                        self.write(" => ");
                        self.inline_body(body);
                    }
                    return;
                }
                Some(this)
            }
            FunctionKind::Constant => None,
            FunctionKind::Cast { r#type } => {
                self.ty(r#type);
                self.write("::This.");
                None
            }
        };
        self.write(function.name.as_str());
        self.generics(&function.generics, head);
        self.parameters(this, &function.parameters);
        self.write(" ");
        self.ty(&function.return_type);
        for (index, bound) in function.this_bounds.iter().enumerate() {
            self.write(if index == 0 { " where This: " } else { " + " });
            self.ty(bound);
        }
        let mut separator = match function.this_bounds.is_empty() {
            true => " where ",
            false => ", ",
        };
        let outliving = function.generics.lifetimes.iter();
        for parameter in outliving.filter(|parameter| !parameter.outlives.is_empty()) {
            self.write(separator);
            self.lifetime_parameter(parameter);
            separator = ", ";
        }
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

    fn parameters(&mut self, this: Option<&ParameterThis>, parameters: &[Parameter]) {
        self.write("(");
        let has_this = this.is_some_and(|this| self.this_parameter(this));
        for (index, parameter) in parameters.iter().enumerate() {
            if index != 0 || has_this {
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

    /// `this`, `mut this`, `&this` or `&mut this`; `false` for a function without one.
    fn this_parameter(&mut self, this: &ParameterThis) -> bool {
        let flags = this.ty;
        if flags == ThisType::NONE {
            return false;
        }
        if flags.contains(ThisType::HAS_REF) {
            self.write("&");
            if let Some(lifetime) = &this.lifetime {
                self.lifetime(lifetime);
                self.write(" ");
            }
        }
        if flags.contains(ThisType::HAS_MUT) {
            self.write("mut ");
        }
        self.write("this");
        true
    }

    /// `<T: A + B>`, nothing when there are none. The first `skip` parameters are written elsewhere (in
    /// the type head), and lifetimes are never written here.
    fn generics(&mut self, generics: &Generics, skip: usize) {
        let parameters = generics.parameters.iter().skip(skip);
        if parameters.len() == 0 {
            return;
        }
        self.write("<");
        let mut first = true;
        for parameter in parameters {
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
        self.type_head("struct", declaration.semantics, name);
        self.generics(&declaration.generics, 0);
        self.view_marker(declaration.view, &declaration.generics.lifetimes);
        self.write("(");
        for (index, field) in declaration.fields.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            if field.visibility != Visibility::Private {
                write_visibility(self, field.visibility);
            }
            match field.write_visibility {
                Visibility::PubCrate => self.write("mut(crate) "),
                Visibility::PubThis => self.write("mut(this) "),
                Visibility::Pub => self.write("mut "),
                Visibility::Private => (),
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
        self.type_head("enum", declaration.semantics, name);
        self.generics(&declaration.generics, 0);
        self.view_marker(declaration.view, &declaration.generics.lifetimes);
        if let Some(representation) = &declaration.representation {
            self.write(" as ");
            self.ty(representation);
        }
        self.write(" (");
        self.indented(|v| {
            for variant in declaration.variants.iter() {
                v.newline();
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
        self.newline();
        self.write(")");
    }

    fn trait_declaration(&mut self, name: &str, declaration: &Trait) {
        self.write("trait ");
        self.write(name);
        self.generics(&declaration.generics, 0);
        for (index, supertrait) in declaration.supertraits.iter().enumerate() {
            self.write(if index == 0 { ": " } else { " + " });
            self.ty(supertrait);
        }
        self.write(" ");
        self.braces(|v| {
            for (index, associated) in declaration.associated_types.iter().enumerate() {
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
            for (index, method) in declaration.methods.iter().enumerate() {
                if index != 0 || !declaration.associated_types.is_empty() {
                    v.newline();
                }
                v.member(*method, Outer::Block);
            }
        });
    }

    fn alias(&mut self, name: &str, alias: &Alias) {
        self.write("type ");
        self.write(name);
        self.generics(&alias.generics, 0);
        self.view_marker(alias.view, &alias.generics.lifetimes);
        self.write(" := ");
        if alias.alias == AliasKind::Distinct {
            self.write("distinct ");
        }
        write_visibility(self, alias.base_visibility);
        self.ty(&alias.r#type);
        if let Some(limit) = alias.limit {
            self.write(" limit ");
            self.inline_body(limit);
        }
    }

    fn implementation(&mut self, implementation: &Implementation) {
        self.ty(&implementation.receiver);
        self.write("::impl");
        let generics = &implementation.generics;
        self.generics(generics, generics.from_head);
        if implementation.constness == Constness::Const {
            self.write(" const");
        }
        let stacked = implementation.traits.len() > 1;
        self.write(if stacked { "(" } else { " " });
        for (index, tr) in implementation.traits.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            self.ty(tr);
        }
        if stacked {
            self.write(")");
        }
        self.write(" ");
        if implementation.associated_types.is_empty() && implementation.members.is_empty() {
            self.write("{}");
            return;
        }
        self.braces(|v| {
            for (index, associated) in implementation.associated_types.iter().enumerate() {
                if index != 0 {
                    v.newline();
                }
                v.write("type ");
                v.write(associated.name.as_str());
                v.write(" := ");
                v.ty(&associated.r#type);
            }
            for (index, member) in implementation.members.iter().enumerate() {
                if index != 0 || !implementation.associated_types.is_empty() {
                    v.newline();
                }
                v.member(*member, Outer::Block);
            }
        });
    }

    /// A method of a trait or an impl, by its definition.
    fn member(&mut self, def: DefId, outer: Outer) {
        match self.hir.item(def) {
            Some(Item {
                kind: ItemKind::Function(function),
                visibility,
                ..
            }) => {
                write_visibility(self, *visibility);
                self.function(function, outer);
                self.flush_note();
            }
            _ => {
                let name = self.definition_name(def);
                self.write(&name);
            }
        }
    }

    fn global(&mut self, name: &str, global: &Global) {
        self.write("const ");
        self.write(name);
        if let Some(r#type) = &global.r#type {
            self.write(" ");
            self.ty(r#type);
        }
        self.write(" := ");
        self.inline_body(global.value);
    }

    fn type_head(&mut self, keyword: &str, semantics: Semantics, name: &str) {
        if semantics == Semantics::Shared {
            self.write("shared ");
        }
        self.write(keyword);
        self.write(" ");
        self.write(name);
    }

    /// `&` or `&['a, 'b: 'a]` of a view type, after its generics.
    fn view_marker(&mut self, view: ViewKind, lifetimes: &[LifetimeParameter]) {
        if view != ViewKind::View {
            return;
        }
        self.write("&");
        if lifetimes.is_empty() {
            return;
        }
        self.write("[");
        for (index, parameter) in lifetimes.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            self.lifetime_parameter(parameter);
        }
        self.write("]");
    }

    fn lifetime_parameter(&mut self, parameter: &LifetimeParameter) {
        self.lifetime(&parameter.lifetime);
        for (index, outlived) in parameter.outlives.iter().enumerate() {
            self.write(if index == 0 { ": " } else { " + " });
            self.lifetime(outlived);
        }
    }
}
