//! Fills a [`DefMapBuilder`] from the parsed files of a crate.
//!
//! The walk has two passes so that the order of the files does not matter. The first defines the items of every
//! file (with their fields, variants and trait methods) and keeps the imports. The second gives the methods and
//! casts to the types they are written for.

use std::path::Path;

use ast::{
    Crate, DeclareKind, DeclarePattern, File, FunctionKind, FunctionSignature, ImplDeclaration,
    StatementKind, TypeModifier, TypeNode, TypeNodeKind, Visibility, visualize::Visualizer,
};
use utils::{
    collections::shared_str::SharedStr,
    span::{FileId, Span},
};
use vocab::Ident;

use crate::{
    CollectFault, DefId, DefMap, DefMapBuilder, ImplTarget, ItemKind, MemberKind, Namespace,
    NewDefinition, PackageIndex,
};

/// A parsed file and the package folder it is in (relative to the crate folder: `src`, `src/net`, `tests`).
#[derive(Debug, Clone, Copy)]
pub struct SourceUnit<'a> {
    pub package: &'a Path,
    pub file: &'a File,
}

/// The [`DefMap`] of one crate. `units` must be in the order the ids should have: the order of
/// `parse_crate`.
pub fn collect_crate<'a>(
    krate: &Crate,
    crate_name: &str,
    units: impl IntoIterator<Item = SourceUnit<'a>>,
) -> (DefMap, Vec<CollectFault>) {
    let mut walker = Walker {
        krate,
        builder: DefMapBuilder::new(krate.id(), SharedStr::new(crate_name)),
        methods: vec![],
        impls: vec![],
    };

    for unit in units {
        walker.unit(unit);
    }
    walker.attach_methods();
    walker.define_impls();
    walker.builder.finish()
}

/// A method or a cast, waiting for the first pass to have defined every type.
struct PendingMethod {
    package: PackageIndex,
    file: FileId,
    signature: FunctionSignature,
}

/// An impl block, waiting for the first pass to have defined every type.
struct PendingImpl {
    place: Place,
    declaration: ImplDeclaration,
}

struct Walker<'a> {
    krate: &'a Crate,
    builder: DefMapBuilder,
    methods: Vec<PendingMethod>,
    impls: Vec<PendingImpl>,
}

impl Walker<'_> {
    fn unit(&mut self, unit: SourceUnit<'_>) {
        let package = self.builder.package(unit.package);
        let file = unit.file.id;

        for import in unit.file.imports.iter() {
            self.builder.add_import(package, file, import.clone());
        }

        for id in unit.file.items.iter() {
            let Ok(statement) = self.krate.statements().get(*id) else {
                continue;
            };

            let at = Place {
                package,
                file,
                span: statement.span,
            };
            match &statement.kind {
                StatementKind::Function(id) => self.function(*id, at),
                StatementKind::ExternBlock(block) => {
                    for function in block.functions.iter() {
                        let signature = &function.signature;
                        let place = at.with_span(signature.span);
                        self.item(
                            ItemKind::Function,
                            &signature.name,
                            signature.visibility,
                            place,
                        );
                    }
                }
                StatementKind::Declare(declare) => {
                    let kind = if declare.pattern.modifier == TypeModifier::Comptime {
                        ItemKind::Constant
                    } else {
                        ItemKind::Global
                    };
                    for name in bound_names(&declare.pattern) {
                        self.item(kind, &name, declare.visibility, at.with_span(name.span));
                    }
                }
                StatementKind::Struct(declaration) => {
                    let parent = self.item(
                        ItemKind::Struct,
                        &declaration.name,
                        declaration.visibility,
                        at,
                    );
                    for field in declaration.fields.iter() {
                        let place = at.with_span(field.name.span);
                        self.member(
                            parent,
                            MemberKind::Field,
                            &field.name,
                            field.visibility,
                            place,
                        );
                    }
                }
                StatementKind::Union(declaration) => {
                    let parent = self.item(
                        ItemKind::Union,
                        &declaration.name,
                        declaration.visibility,
                        at,
                    );
                    for variant in declaration.variants.iter() {
                        let place = at.with_span(variant.name.span);
                        let visibility = declaration.visibility;
                        self.member(
                            parent,
                            MemberKind::Variant,
                            &variant.name,
                            visibility,
                            place,
                        );
                    }
                }
                StatementKind::Enum(declaration) => {
                    let parent = self.item(
                        ItemKind::Enum,
                        &declaration.name,
                        declaration.visibility,
                        at,
                    );
                    for variant in declaration.variants.iter() {
                        let place = at.with_span(variant.name.span);
                        let visibility = declaration.visibility;
                        self.member(
                            parent,
                            MemberKind::Variant,
                            &variant.name,
                            visibility,
                            place,
                        );
                    }
                }
                // an impl block hangs on the type it is for, which the first pass has to define first
                StatementKind::Impl(declaration) => self.impls.push(PendingImpl {
                    place: at,
                    declaration: declaration.clone(),
                }),
                StatementKind::TypeAlias(declaration) => {
                    let definition = at.definition((), &declaration.name, declaration.visibility);
                    self.builder.define_alias(
                        definition,
                        declaration.ty.clone(),
                        declaration.alias.is_distinct(),
                    );
                }
                StatementKind::Trait(declaration) => {
                    let parent = self.item(
                        ItemKind::Trait,
                        &declaration.name,
                        declaration.visibility,
                        at,
                    );
                    for associated in declaration.associated_types.iter() {
                        let name = &associated.name;
                        let place = at.with_span(name.span);
                        let visibility = declaration.visibility;
                        self.member(parent, MemberKind::AssociatedType, name, visibility, place);
                    }
                    for method in declaration.methods.iter() {
                        let name = &method.signature.name;
                        let place = at.with_span(name.span);
                        let visibility = declaration.visibility;
                        self.member(parent, MemberKind::TraitMethod, name, visibility, place);
                    }
                }
                // imports are in `File::imports`; the rest cannot stand in a package
                StatementKind::Import
                | StatementKind::Expression { .. }
                | StatementKind::Assign { .. }
                | StatementKind::Return { .. } => {}
            }
        }
    }

    fn function(&mut self, id: ast::FunctionId, at: Place) {
        let Ok(function) = self.krate.functions().get(id) else {
            return;
        };

        let signature = &function.signature;
        match signature.kind {
            FunctionKind::Normal => {
                let place = at.with_span(signature.span);
                self.item(
                    ItemKind::Function,
                    &signature.name,
                    signature.visibility,
                    place,
                );
            }
            // only in a trait or an impl, whose members are defined with it
            FunctionKind::Constant => (),
            FunctionKind::Method { .. } | FunctionKind::Cast { .. } => {
                self.methods.push(PendingMethod {
                    package: at.package,
                    file: at.file,
                    signature: signature.clone(),
                });
            }
        }
    }

    fn item(&mut self, kind: ItemKind, name: &Ident, visibility: Visibility, at: Place) -> DefId {
        self.builder.define(at.definition(kind, name, visibility))
    }

    fn member(
        &mut self,
        parent: DefId,
        kind: MemberKind,
        name: &Ident,
        visibility: Visibility,
        at: Place,
    ) -> DefId {
        self.builder
            .define_member(parent, at.definition(kind, name, visibility))
    }

    /// A method or cast belongs to the type with the name of its receiver in its own package, when its file can see
    /// that type. Anything else (a type from another package, a primitive, an array) is left to the next stage.
    fn attach_methods(&mut self) {
        for pending in std::mem::take(&mut self.methods) {
            let signature = &pending.signature;
            let (receiver, kind) = match &signature.kind {
                FunctionKind::Method { ty, .. } => (ty, MemberKind::Method),
                FunctionKind::Cast { ty } => (ty, MemberKind::Cast),
                FunctionKind::Normal | FunctionKind::Constant => continue,
            };

            let at = Place {
                package: pending.package,
                file: pending.file,
                span: signature.span,
            };
            let definition = at.definition(kind, &signature.name, signature.visibility);

            let owner = receiver_name(receiver).and_then(|name| {
                self.builder
                    .lookup(pending.package, Namespace::Type, name, pending.file)
                    .first()
                    .copied()
            });

            match owner {
                Some(parent) => {
                    self.builder.define_member(parent, definition);
                }
                None => {
                    let text = SharedStr::new(&receiver_text(self.krate, receiver));
                    self.builder
                        .define_unattached_member(text, receiver.clone(), definition);
                }
            }
        }
    }
}

impl Walker<'_> {
    /// Gives each impl block an id, under the type it is for when that is a type of its own package, with its
    /// methods and associated types as members. The names of a trait impl are the trait's, so no namespace
    /// gets them.
    fn define_impls(&mut self) {
        for pending in std::mem::take(&mut self.impls) {
            let PendingImpl { place, declaration } = pending;
            let receiver = &declaration.receiver;
            let owner = receiver_name(receiver).and_then(|name| {
                self.builder
                    .lookup(place.package, Namespace::Type, name, place.file)
                    .first()
                    .copied()
            });

            let definition = NewDefinition {
                kind: (),
                name: SharedStr::new(""),
                visibility: Visibility::default(),
                package: place.package,
                file: place.file,
                span: place.span,
            };
            let target = ImplTarget {
                receiver: receiver.clone(),
                receiver_text: SharedStr::new(&receiver_text(self.krate, receiver)),
                traits: declaration.traits.to_vec(),
            };
            let id = self.builder.define_impl(owner, definition, target);

            for member in declaration.members.iter() {
                let Ok(statement) = self.krate.statements().get(*member) else {
                    continue;
                };
                let StatementKind::Function(function) = &statement.kind else {
                    continue;
                };
                let Ok(function) = self.krate.functions().get(*function) else {
                    continue;
                };

                let signature = &function.signature;
                let at = place.with_span(signature.span);
                let method = at.definition(
                    MemberKind::ImplMethod,
                    &signature.name,
                    signature.visibility,
                );
                self.builder.define_member(id, method);
            }

            for associated in declaration.associated_types.iter() {
                let at = place.with_span(associated.name.span);
                let definition = at.definition(
                    MemberKind::AssociatedType,
                    &associated.name,
                    Visibility::default(),
                );
                self.builder.define_member(id, definition);
            }
        }
    }
}

/// Where a definition is, so the walk does not pass three things everywhere.
#[derive(Clone, Copy)]
struct Place {
    package: PackageIndex,
    file: FileId,
    span: Span,
}

impl Place {
    fn with_span(self, span: Span) -> Self {
        Self { span, ..self }
    }

    fn definition<K>(self, kind: K, name: &Ident, visibility: Visibility) -> NewDefinition<K> {
        NewDefinition {
            kind,
            name: name.str.clone(),
            visibility,
            package: self.package,
            file: self.file,
            span: self.span,
        }
    }
}

/// Every name a top-level declaration binds: `A` for `A := 1`, `a` and `b` for `(a, b) := pair`.
fn bound_names(pattern: &DeclarePattern) -> Vec<Ident> {
    let mut names = vec![];
    collect_names(pattern, &mut names);
    names
}

fn collect_names(pattern: &DeclarePattern, names: &mut Vec<Ident>) {
    match &pattern.kind {
        DeclareKind::Discard => {}
        DeclareKind::Variable(name) => names.push(name.clone()),
        DeclareKind::Tuple(items) => {
            for item in items.iter() {
                collect_names(item, names);
            }
        }
        DeclareKind::Constructor { fields, .. } | DeclareKind::NamedTuple { fields, .. } => {
            for field in fields.iter() {
                match (&field.pattern, &field.name) {
                    (Some(inner), _) => collect_names(inner, names),
                    (None, Some(name)) => names.push(name.clone()),
                    (None, None) => {}
                }
            }
        }
    }
}

/// The name of the type a method block is written for, when it is a named type.
fn receiver_name(receiver: &TypeNode) -> Option<&str> {
    match &receiver.kind {
        TypeNodeKind::Custom(name) | TypeNodeKind::Generic { name, .. } => Some(name),
        _ => None,
    }
}

fn receiver_text(krate: &Crate, receiver: &TypeNode) -> String {
    let mut printer = Visualizer::new(krate);
    printer.ty(receiver);
    printer.finish()
}
