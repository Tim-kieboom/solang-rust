//! Fills a [`DefMapBuilder`] from the parsed files of a crate.
//!
//! The walk has two passes so that the order of the files does not matter. The first defines the items of every
//! file (with their fields, variants and trait methods) and keeps the imports. The second gives the methods and
//! casts to the types they are written for.

use std::{collections::HashMap, path::Path};

use ast::{
    BodyId, Crate, DeclareKind, DeclarePattern, File, FunctionKind, FunctionSignature,
    ImplDeclaration, StatementId, StatementKind, TypeModifier, TypeNode, TypeNodeKind, Visibility,
    visualize::Visualizer,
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
    pub layer: Layer,
}

/// Which layer of its package the items of a file are in (GRAMMAR 2.1, O180): those of a test file are seen by
/// test files only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Package,
    Test,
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
        member_types: vec![],
    };

    let mut files = HashMap::new();
    for unit in units {
        if unit.layer == Layer::Test {
            walker.builder.test_file(unit.file.id);
        }
        let package = walker.unit(unit);
        files.insert(unit.file.id, package);
    }
    walker.blocks(&files);
    // every owner is defined now, and the methods of a member type need the member
    walker.define_member_types();
    walker.attach_methods();
    walker.define_impls();
    walker.builder.finish()
}

/// A method or a cast, waiting for the first pass to have defined every type.
struct PendingMethod {
    package: PackageIndex,
    file: FileId,
    signature: FunctionSignature,
    /// the body it is written in; `None` for one at the top level of a file
    block: Option<BodyId>,
}

/// An impl block, waiting for the first pass to have defined every type.
struct PendingImpl {
    place: Place,
    declaration: ImplDeclaration,
    block: Option<BodyId>,
}

/// A member type, waiting for its owner to be defined.
struct PendingMemberType {
    place: Place,
    owner: TypeNode,
    generics: usize,
    item: StatementId,
    block: Option<BodyId>,
}

/// Where a type is declared.
#[derive(Clone, Copy)]
enum Home {
    Package,
    Block(BodyId),
    Member(DefId),
}

impl From<Option<BodyId>> for Home {
    fn from(block: Option<BodyId>) -> Self {
        block.map_or(Self::Package, Self::Block)
    }
}

struct Walker<'a> {
    krate: &'a Crate,
    builder: DefMapBuilder,
    methods: Vec<PendingMethod>,
    impls: Vec<PendingImpl>,
    member_types: Vec<PendingMemberType>,
}

impl Walker<'_> {
    fn unit(&mut self, unit: SourceUnit<'_>) -> PackageIndex {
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
            self.item_statement(&statement.kind, at);
        }
        package
    }

    fn item_statement(&mut self, statement: &StatementKind, at: Place) {
        match statement {
            StatementKind::Function(id) => self.function(*id, at, None),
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
            StatementKind::Struct(_)
            | StatementKind::Enum(_)
            | StatementKind::TypeAlias(_)
            | StatementKind::Impl(_)
            | StatementKind::MemberType { .. } => self.type_statement(statement, at, None),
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
            | StatementKind::BodyImport(_)
            | StatementKind::Expression { .. }
            | StatementKind::Assign { .. }
            | StatementKind::Return { .. } => {}
        }
    }

    /// A type or an impl, of a package or of the body `block`.
    fn type_statement(&mut self, statement: &StatementKind, at: Place, block: Option<BodyId>) {
        match statement {
            StatementKind::MemberType {
                owner,
                generics,
                item,
            } => self.member_types.push(PendingMemberType {
                place: at,
                owner: owner.clone(),
                generics: generics.len(),
                item: *item,
                block,
            }),
            _ => {
                self.declaration(statement, at, block.into());
            }
        }
    }

    fn define_member_types(&mut self) {
        for pending in std::mem::take(&mut self.member_types) {
            let owner = self.receiver_owner(&pending.owner, pending.place, pending.block);
            let Ok(statement) = self.krate.statements().get(pending.item) else {
                continue;
            };
            let at = pending.place.with_span(statement.span);
            if let Some(owner) = owner {
                let defined = self.declaration(&statement.kind, at, Home::Member(owner));
                if let Some(id) = defined {
                    self.builder.set_member_generics(id, pending.generics);
                }
            }
        }
    }

    /// The type or impl `statement` declares; the id of a type.
    fn declaration(&mut self, statement: &StatementKind, at: Place, home: Home) -> Option<DefId> {
        match statement {
            StatementKind::Struct(declaration) => {
                let parent = self.type_item(
                    ItemKind::Struct,
                    &declaration.name,
                    declaration.visibility,
                    at,
                    home,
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
                Some(parent)
            }
            StatementKind::Enum(declaration) => {
                let parent = self.type_item(
                    ItemKind::Enum,
                    &declaration.name,
                    declaration.visibility,
                    at,
                    home,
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
                Some(parent)
            }
            StatementKind::TypeAlias(declaration) => {
                let id = self.type_item(
                    ItemKind::TypeAlias,
                    &declaration.name,
                    declaration.visibility,
                    at,
                    home,
                );
                let distinct = declaration.alias.is_distinct();
                self.builder.set_alias(id, declaration.ty.clone(), distinct);
                Some(id)
            }
            // an impl block hangs on the type it is for, which the first pass has to define first
            StatementKind::Impl(declaration) => {
                let block = match home {
                    Home::Block(block) => Some(block),
                    Home::Package | Home::Member(_) => None,
                };
                self.impls.push(PendingImpl {
                    place: at,
                    declaration: declaration.clone(),
                    block,
                });
                None
            }
            _ => None,
        }
    }

    fn type_item(
        &mut self,
        kind: ItemKind,
        name: &Ident,
        visibility: Visibility,
        at: Place,
        home: Home,
    ) -> DefId {
        match home {
            Home::Package => self.item(kind, name, visibility, at),
            Home::Block(block) => {
                let definition = at.definition(kind, name, visibility);
                self.builder.define_local(block, definition)
            }
            Home::Member(owner) => {
                let definition = at.definition(kind, name, visibility);
                self.builder.define_member_type(owner, definition)
            }
        }
    }

    /// The types, methods and impls written inside bodies (GRAMMAR 4.5). Every body of the crate is in one
    /// arena, so they are found without walking the expressions they are in.
    fn blocks(&mut self, files: &HashMap<FileId, PackageIndex>) {
        let krate = self.krate;
        for (block, body) in krate.bodies().iter() {
            for id in body.statements.iter() {
                let Ok(statement) = krate.statements().get(*id) else {
                    continue;
                };
                let file = statement.span.path;
                let Some(package) = files.get(&file).copied() else {
                    continue;
                };
                let at = Place {
                    package,
                    file,
                    span: statement.span,
                };
                match &statement.kind {
                    // a nested function is an item of the body around it, which lowering knows
                    StatementKind::Function(id) => self.function(*id, at, Some(block)),
                    StatementKind::BodyImport(imports) => {
                        for import in imports.iter() {
                            let import = import.clone();
                            self.builder
                                .add_block_import(block, body.span, package, file, import);
                        }
                    }
                    kind => self.type_statement(kind, at, Some(block)),
                }
            }
        }
    }

    /// The type a method or impl written in `block`, or at the top level, is for, when it is declared there.
    fn receiver_owner(
        &self,
        receiver: &TypeNode,
        at: Place,
        block: Option<BodyId>,
    ) -> Option<DefId> {
        let (name, member) = receiver_name(receiver)?;
        let owner = match block {
            Some(block) => self.builder.local(block, name),
            None => self
                .builder
                .lookup(at.package, Namespace::Type, name, at.file)
                .first()
                .copied(),
        }?;
        match member {
            Some(member) => self.builder.member_type(owner, member),
            None => Some(owner),
        }
    }

    fn function(&mut self, id: ast::FunctionId, at: Place, block: Option<BodyId>) {
        let Ok(function) = self.krate.functions().get(id) else {
            return;
        };

        let signature = &function.signature;
        match signature.kind {
            FunctionKind::Normal if block.is_some() => (),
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
                    block,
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

            let owner = self.receiver_owner(receiver, at, pending.block);

            match owner {
                Some(parent) => {
                    self.builder.define_member(parent, definition);
                }
                // of a type from elsewhere, which lowering reports (`NonLocalImpl`)
                None if pending.block.is_some() => (),
                None => {
                    let text = SharedStr::new(&receiver_text(self.krate, receiver));
                    let member =
                        self.builder
                            .define_unattached_member(text, receiver.clone(), definition);
                    if !signature.block_generics.is_empty() {
                        self.builder
                            .set_block_generics(member, signature.block_generics.clone());
                    }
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
            let PendingImpl {
                place,
                declaration,
                block,
            } = pending;
            let receiver = &declaration.receiver;
            let owner = self.receiver_owner(receiver, place, block);
            if block.is_some() && owner.is_none() {
                continue;
            }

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
            if let Some(owner) = owner {
                for associated in declaration.associated_types.iter() {
                    let at = place.with_span(associated.name.span);
                    self.builder
                        .check_against_member_type(owner, &associated.name, at.span);
                }
            }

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
/// The type a receiver names, and the member type of it when it names one (`MyMap.Entry`, `Map<K, V>.Entry`).
fn receiver_name(receiver: &TypeNode) -> Option<(&str, Option<&str>)> {
    match &receiver.kind {
        TypeNodeKind::Custom(name) | TypeNodeKind::Generic { name, .. } => {
            Some(match name.split_once('.') {
                Some((owner, member)) => (owner, Some(member)),
                None => (name, None),
            })
        }
        TypeNodeKind::Member { owner, name } => {
            let (owner, _) = receiver_name(owner)?;
            Some((owner, Some(name.as_str())))
        }
        _ => None,
    }
}

fn receiver_text(krate: &Crate, receiver: &TypeNode) -> String {
    let mut printer = Visualizer::new(krate);
    printer.ty(receiver);
    printer.finish()
}
