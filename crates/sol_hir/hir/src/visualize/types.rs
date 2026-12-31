use ast::{ArrayKind, Lifetime};
use utils::collections::array::Arr;

use collect::DefId;

use crate::{ItemKind, LanguageItem, Path, Resolution, Type, TypeKind, visualize::Visualizer};

impl Visualizer<'_> {
    pub fn ty(&mut self, ty: &Type) {
        match &ty.kind {
            TypeKind::Path(path) => self.path(path, &[]),
            TypeKind::Bound { path, bindings } => {
                let bindings: Vec<_> = bindings.iter().collect();
                self.path(path, &bindings);
            }
            TypeKind::Ref {
                lifetime,
                mutable,
                inner,
            } => {
                self.write("&");
                self.lifetime_prefix(lifetime.as_ref());
                if mutable.is_mut() {
                    self.write("mut ");
                }
                self.ty(inner);
            }
            TypeKind::Pointer(inner) => {
                self.write("*");
                self.ty(inner);
            }
            TypeKind::Function {
                kind,
                asyncness,
                parameters,
                return_type,
            } => {
                if asyncness.is_async() {
                    self.write("async ");
                }
                self.write(&format!("{kind:?}("));
                self.types(parameters);
                self.write(")");
                if let Some(return_type) = return_type {
                    self.write(" ");
                    self.ty(return_type);
                }
            }
            TypeKind::Weak(inner) => {
                self.write("weak ");
                self.ty(inner);
            }
            TypeKind::Optional(inner) => {
                self.write("?");
                self.ty(inner);
            }
            TypeKind::View { inner, lifetimes } => {
                self.ty(inner);
                self.write("&");
                match lifetimes.len() {
                    0 => (),
                    1 => self.lifetime(&lifetimes[0]),
                    _ => {
                        self.write("[");
                        for (index, lifetime) in lifetimes.iter().enumerate() {
                            if index != 0 {
                                self.write(", ");
                            }
                            self.lifetime(lifetime);
                        }
                        self.write("]");
                    }
                }
            }
            TypeKind::Dyn(bounds) => {
                self.write("dyn ");
                self.bounds(bounds);
            }
            TypeKind::Opaque(bounds) => {
                self.write("impl ");
                self.bounds(bounds);
            }
            TypeKind::Tuple(items) => {
                self.write("(");
                self.types(items);
                self.write(")");
            }
            TypeKind::NamedTuple(fields) => {
                self.write("(");
                for (index, field) in fields.iter().enumerate() {
                    if index != 0 {
                        self.write(", ");
                    }
                    self.write(field.name.as_str());
                    self.write(" ");
                    self.ty(&field.r#type);
                }
                self.write(")");
            }
            TypeKind::Array {
                kind,
                length,
                lifetime,
                element,
            } => {
                match length {
                    Some(length) => {
                        self.write("[");
                        self.inline_body(*length);
                        self.write("]");
                    }
                    None => self.array_kind(*kind, lifetime.as_ref()),
                }
                self.ty(element);
            }
            TypeKind::Infer => self.write("_"),
            TypeKind::Error => self.write("<error>"),
        }
    }

    /// `a, b, c`
    pub(super) fn types(&mut self, types: &[Type]) {
        for (index, ty) in types.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            self.ty(ty);
        }
    }

    /// `A + B`
    fn bounds(&mut self, bounds: &Arr<Type>) {
        for (index, bound) in bounds.iter().enumerate() {
            if index != 0 {
                self.write(" + ");
            }
            self.ty(bound);
        }
    }

    pub(super) fn lifetime(&mut self, lifetime: &Lifetime) {
        self.write("'");
        self.write(lifetime.name.as_str());
    }

    fn lifetime_prefix(&mut self, lifetime: Option<&Lifetime>) {
        if let Some(lifetime) = lifetime {
            self.lifetime(lifetime);
            self.write(" ");
        }
    }

    fn array_kind(&mut self, kind: ArrayKind, lifetime: Option<&Lifetime>) {
        self.write("[");
        match kind {
            ArrayKind::Fixed(length) => self.write(&length.to_string()),
            // written with its body
            ArrayKind::Computed(_) => (),
            ArrayKind::Inferred => self.write("_"),
            ArrayKind::NoLen => (),
            ArrayKind::RefSlice | ArrayKind::MutRefSlice => {
                self.write("&");
                self.lifetime_prefix(lifetime);
                if kind == ArrayKind::MutRefSlice {
                    self.write("mut");
                }
            }
            ArrayKind::Dynamic => self.write("dyn"),
            ArrayKind::Unsized => self.write(".."),
        }
        self.write("]");
    }

    /// A path with its generic arguments, then the type-relative tail, with the bindings of a bound
    /// (`Iterator<Item = T>`) inside the first `<..>`.
    pub(super) fn path(&mut self, path: &Path, bindings: &[&crate::AssociatedTypeBinding]) {
        self.resolution(path.resolution);
        let open = !path.generics.is_empty() || !bindings.is_empty();
        if open {
            self.write("<");
            self.types(&path.generics);
            for (index, binding) in bindings.iter().enumerate() {
                if index != 0 || !path.generics.is_empty() {
                    self.write(", ");
                }
                self.write(binding.name.as_str());
                self.write(" = ");
                self.ty(&binding.r#type);
            }
            self.write(">");
        }
        for segment in path.tail.iter() {
            self.write(".");
            self.write(segment.name.as_str());
            if !segment.generics.is_empty() {
                self.write("<");
                self.types(&segment.generics);
                self.write(">");
            }
        }
    }

    /// What a resolved name prints as.
    pub(super) fn resolution(&mut self, resolution: Resolution) {
        match resolution {
            Resolution::Definition(def) => {
                let name = self.definition_name(def);
                self.write(&name);
            }
            Resolution::Local(local) => {
                let name = self.current().local(local).name.as_str().to_owned();
                self.write(&name);
            }
            Resolution::Capture(index) => {
                let name = self
                    .captures
                    .last()
                    .and_then(|names| names.get(index as usize))
                    .cloned();
                match name {
                    Some(name) => self.write(&name),
                    None => self.write(&format!("<capture {index}>")),
                }
            }
            Resolution::Primitive(primitive) => self.write(primitive.as_str()),
            Resolution::ThisType => self.write("This"),
            Resolution::ThisValue => self.write("this"),
            Resolution::Generic { owner, index } => match self.generic_name(owner, index) {
                Some(name) => self.write(&name),
                None => {
                    let name = self.definition_name(owner);
                    self.write(&format!("<generic {index} of {name}>"));
                }
            },
            Resolution::Nested(id) => match self.hir.nested(id) {
                Some(function) => self.write(function.name.as_str()),
                None => self.write("<missing function>"),
            },
            Resolution::Language(item) => self.write(language_item_name(item)),
            Resolution::Expected => self.write("<expected>"),
            Resolution::Error => self.write("<unresolved>"),
        }
    }
}

impl Visualizer<'_> {
    /// The name of a generic parameter, from the item that declares it.
    fn generic_name(&self, owner: DefId, index: u32) -> Option<String> {
        let generics = match &self.hir.item(owner)?.kind {
            ItemKind::Function(function) => &function.generics,
            ItemKind::Struct(declaration) => &declaration.generics,
            ItemKind::Enum(declaration) => &declaration.generics,
            ItemKind::Trait(declaration) => &declaration.generics,
            ItemKind::Alias(alias) => &alias.generics,
            ItemKind::Implementation(implementation) => &implementation.generics,
            ItemKind::Global(_) | ItemKind::Error => return None,
        };
        let parameter = generics.parameters.get(index as usize)?;
        Some(parameter.name.as_str().to_owned())
    }
}

fn language_item_name(item: LanguageItem) -> &'static str {
    match item {
        LanguageItem::Option => "Option",
        LanguageItem::OptionSome => "Option.Some",
        LanguageItem::OptionNone => "Option.None",
        LanguageItem::Result => "Result",
        LanguageItem::ResultOk => "Result.Ok",
        LanguageItem::ResultErr => "Result.Err",
        LanguageItem::IntoIterator => "IntoIterator",
        LanguageItem::IntoIteratorIntoIter => "IntoIterator.intoIter",
        LanguageItem::IteratorNext => "Iterator.next",
        LanguageItem::IteratorEnumerate => "Iterator.enumerate",
        LanguageItem::CopyCopy => "Copy.copy",
        LanguageItem::Get => "get",
        LanguageItem::Range => "Range",
        LanguageItem::RangeInclusive => "RangeInclusive",
        LanguageItem::TryBranch => "Try.branch",
        LanguageItem::TryFromResidual => "Try.fromResidual",
        LanguageItem::ControlFlowContinue => "ControlFlow.Continue",
        LanguageItem::ControlFlowBreak => "ControlFlow.Break",
        LanguageItem::ContractOld => "old",
        LanguageItem::FormatStart => "formatStart",
        LanguageItem::FormatText => "formatText",
        LanguageItem::FormatDisplay => "formatDisplay",
        LanguageItem::FormatDebug => "formatDebug",
        LanguageItem::FormatDone => "formatDone",
        LanguageItem::FormatSpec => "formatSpec",
        LanguageItem::FormatDisplaySpec => "formatDisplaySpec",
        LanguageItem::FormatDebugSpec => "formatDebugSpec",
    }
}
