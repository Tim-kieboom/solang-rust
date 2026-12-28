//! The items of a file and their signatures.

use ast::{
    DeclareKind, EnumDeclaration, ExternBlock, ImplDeclaration, StatementId, StatementKind,
    StructDeclaration, TraitDeclaration, TypeAliasDeclaration, VariantKind, Visibility,
};
use collect::{DefId, Viewer};
use hir::{BodyKind, Item, ItemKind};
use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    span::Span,
};

use crate::{
    LowerFaultKind, SourceFile,
    context::Context,
    function::{FunctionSource, Lowerer, ScopedGeneric, mutability, type_head_generics},
};

/// The parts of an item that do not depend on its kind.
struct Declared {
    def: DefId,
    span: Span,
    attributes: Arr<ast::Attribute>,
    visibility: Visibility,
}

impl Declared {
    fn item(self, kind: ItemKind) -> Item {
        Item {
            def: self.def,
            span: self.span,
            attributes: self.attributes,
            visibility: self.visibility,
            kind,
        }
    }
}

impl Context<'_> {
    pub(crate) fn lower_file(&mut self, source: &SourceFile<'_>) {
        let Some(package) = self.map.package_of_folder(source.package) else {
            self.fault(
                LowerFaultKind::Internal("a file of a package the DefMap does not have".into()),
                Span::new_error(),
            );
            return;
        };
        let viewer = Viewer {
            krate: self.krate.id(),
            package,
            file: source.file.id,
        };

        self.hir
            .add_inner_attributes(source.file.attributes.iter().cloned());

        for id in source.file.items.iter() {
            self.lower_item(viewer, *id);
        }
    }

    /// Gives the definition of the item, when it has one of its own.
    pub(crate) fn lower_item(&mut self, viewer: Viewer, id: StatementId) -> Option<DefId> {
        let krate = self.krate;
        let statement = krate.statements().get(id).ok()?;
        let span = statement.span;
        match &statement.kind {
            StatementKind::Function(function) => {
                let function = krate.functions().get(*function).ok()?;
                let signature = &function.signature;
                let name = &signature.name.str;
                let definition = self
                    .find_definition(viewer.file, span, name)
                    .or_else(|| self.definition(viewer.file, signature.span, name));
                let owner = definition?;
                Lowerer::lower_function(
                    self,
                    FunctionSource {
                        owner,
                        viewer,
                        signature,
                        body: Some(function.body),
                        foreign: None,
                        span,
                        outer: Vec::new(),
                        declares_head: true,
                    },
                );
                Some(owner)
            }
            StatementKind::ExternBlock(block) => {
                self.extern_block(viewer, block);
                None
            }
            StatementKind::Struct(declaration) => self.structure(viewer, span, declaration, &[]),
            StatementKind::Enum(declaration) => self.enumeration(viewer, span, declaration, &[]),
            StatementKind::TypeAlias(declaration) => self.alias(viewer, span, declaration, &[]),
            // a member type has the type parameters of its owner before any it may have
            StatementKind::MemberType { generics, item, .. } => {
                let item = krate.statements().get(*item).ok()?;
                let span = item.span;
                match &item.kind {
                    StatementKind::Struct(declaration) => {
                        self.structure(viewer, span, declaration, generics)
                    }
                    StatementKind::Enum(declaration) => {
                        self.enumeration(viewer, span, declaration, generics)
                    }
                    StatementKind::TypeAlias(declaration) => {
                        self.alias(viewer, span, declaration, generics)
                    }
                    _ => None,
                }
            }
            StatementKind::Trait(declaration) => self.trait_item(viewer, span, declaration),
            StatementKind::Impl(declaration) => self.implementation(viewer, span, declaration),
            StatementKind::Declare(declare) => {
                self.global(viewer, span, declare);
                None
            }
            // imports are in `File::imports`; the rest cannot stand in a package
            StatementKind::Import
            | StatementKind::BodyImport(_)
            | StatementKind::Expression { .. }
            | StatementKind::Assign { .. }
            | StatementKind::Return { .. } => None,
        }
    }

    fn extern_block(&mut self, viewer: Viewer, block: &ExternBlock) {
        for function in block.functions.iter() {
            let signature = &function.signature;
            let Some(owner) = self.definition(viewer.file, signature.span, &signature.name.str)
            else {
                continue;
            };
            Lowerer::lower_function(
                self,
                FunctionSource {
                    owner,
                    viewer,
                    signature,
                    body: None,
                    foreign: Some(function.foreign.clone()),
                    span: signature.span,
                    outer: Vec::new(),
                    declares_head: true,
                },
            );
        }
    }

    fn not_lowered(&mut self, what: &str, span: Span) {
        self.fault(LowerFaultKind::NotYetLowered { what: what.into() }, span);
    }

    fn structure(
        &mut self,
        viewer: Viewer,
        span: Span,
        declaration: &StructDeclaration,
        inherited: &[ast::GenericType],
    ) -> Option<DefId> {
        let def = self.definition(viewer.file, span, &declaration.name.str)?;
        if !declaration.invariants.is_empty() {
            self.not_lowered("invariant", span);
        }

        let mut lowerer = Lowerer::new(self, viewer, def, Vec::new());
        let generics = lowerer.generics_of(
            inherited.to_vec(),
            &declaration.lifetimes,
            &declaration.generics,
        );
        let fields = declaration
            .fields
            .iter()
            .map(|field| {
                let span = field.name.span;
                hir::Field {
                    attributes: field.attributes.clone(),
                    visibility: field.visibility,
                    write_visibility: field.write_visibility,
                    name: field.name.clone(),
                    r#type: lowerer.lower_type(&field.ty),
                    default: field
                        .default
                        .map(|value| lowerer.standalone_body(BodyKind::Default, value, &[], span)),
                }
            })
            .collect();

        let item = Declared {
            def,
            span,
            attributes: declaration.attributes.clone(),
            visibility: declaration.visibility,
        }
        .item(ItemKind::Struct(hir::Struct {
            semantics: declaration.semantics,
            view: declaration.view,
            generics,
            fields: Arr::from_vec(fields),
            holds: declaration.holds.clone(),
            invariants: Arr::new(),
        }));
        self.hir.insert_item(item);
        Some(def)
    }

    fn enumeration(
        &mut self,
        viewer: Viewer,
        span: Span,
        declaration: &EnumDeclaration,
        inherited: &[ast::GenericType],
    ) -> Option<DefId> {
        let def = self.definition(viewer.file, span, &declaration.name.str)?;
        if !declaration.invariants.is_empty() {
            self.not_lowered("invariant", span);
        }

        let mut lowerer = Lowerer::new(self, viewer, def, Vec::new());
        let generics = lowerer.generics_of(
            inherited.to_vec(),
            &declaration.lifetimes,
            &declaration.generics,
        );
        let representation = declaration
            .representation
            .as_ref()
            .map(|node| lowerer.lower_type(node));
        let variants = declaration
            .variants
            .iter()
            .map(|variant| {
                let span = variant.name.span;
                let shape = match &variant.kind {
                    VariantKind::Unit => hir::VariantShape::Unit,
                    VariantKind::Tuple(items) => hir::VariantShape::Tuple(Arr::from_vec(
                        items
                            .iter()
                            .map(|item| hir::PayloadItem {
                                attributes: item.attributes.clone(),
                                r#type: lowerer.lower_type(&item.ty),
                            })
                            .collect(),
                    )),
                    VariantKind::Named(fields) => hir::VariantShape::Named(Arr::from_vec(
                        fields
                            .iter()
                            .map(|field| hir::NamedField {
                                name: field.name.clone(),
                                r#type: lowerer.lower_type(&field.ty),
                            })
                            .collect(),
                    )),
                };
                hir::Variant {
                    attributes: variant.attributes.clone(),
                    name: variant.name.clone(),
                    shape,
                    discriminant: variant
                        .value
                        .map(|value| lowerer.standalone_body(BodyKind::Compile, value, &[], span)),
                }
            })
            .collect();

        let item = Declared {
            def,
            span,
            attributes: declaration.attributes.clone(),
            visibility: declaration.visibility,
        }
        .item(ItemKind::Enum(hir::Enum {
            semantics: declaration.semantics,
            view: declaration.view,
            generics,
            representation,
            variants: Arr::from_vec(variants),
            holds: declaration.holds.clone(),
            invariants: Arr::new(),
        }));
        self.hir.insert_item(item);
        Some(def)
    }

    fn alias(
        &mut self,
        viewer: Viewer,
        span: Span,
        declaration: &TypeAliasDeclaration,
        inherited: &[ast::GenericType],
    ) -> Option<DefId> {
        let def = self.definition(viewer.file, span, &declaration.name.str)?;

        let mut lowerer = Lowerer::new(self, viewer, def, Vec::new());
        let generics = lowerer.generics_of(
            inherited.to_vec(),
            &declaration.lifetimes,
            &declaration.generics,
        );
        let r#type = lowerer.lower_type(&declaration.ty);
        let limit = declaration
            .limit
            .map(|value| lowerer.standalone_body(BodyKind::Compile, value, &[], span));

        let item = Declared {
            def,
            span,
            attributes: declaration.attributes.clone(),
            visibility: declaration.visibility,
        }
        .item(ItemKind::Alias(hir::Alias {
            generics,
            view: declaration.view,
            alias: declaration.alias,
            base_visibility: declaration.base_visibility,
            r#type,
            limit,
        }));
        self.hir.insert_item(item);
        Some(def)
    }

    fn trait_item(
        &mut self,
        viewer: Viewer,
        span: Span,
        declaration: &TraitDeclaration,
    ) -> Option<DefId> {
        let def = self.definition(viewer.file, span, &declaration.name.str)?;
        if !declaration.laws.is_empty() {
            self.not_lowered("law", span);
        }

        let mut lowerer = Lowerer::new(self, viewer, def, Vec::new());
        let generics = lowerer.generics_of(Vec::new(), &Arr::new(), &declaration.generics);
        let supertraits = lowerer.types(&declaration.supertraits);
        let outer = lowerer.generics.clone();
        let mut lowered = Vec::new();
        for associated in declaration.associated_types.iter() {
            let bounds = lowerer.types(&associated.bounds);
            let default = associated.default.as_ref().map(|it| lowerer.lower_type(it));
            lowered.push((associated.name.clone(), bounds, default));
        }
        let associated_types: Vec<_> = lowered
            .into_iter()
            .filter_map(|(name, bounds, default)| {
                let def = self.definition(viewer.file, name.span, &name.str)?;
                Some(hir::TraitAssociatedType {
                    def,
                    name,
                    bounds,
                    default,
                })
            })
            .collect();

        let mut methods = Vec::new();
        for method in declaration.methods.iter() {
            let signature = &method.signature;
            let name = &signature.name;
            let Some(owner) = self.definition(viewer.file, name.span, &name.str) else {
                continue;
            };
            methods.push(owner);
            Lowerer::lower_function(
                self,
                FunctionSource {
                    owner,
                    viewer,
                    signature,
                    body: method.body,
                    foreign: None,
                    span: signature.span,
                    outer: outer.clone(),
                    declares_head: false,
                },
            );
        }

        let item = Declared {
            def,
            span,
            attributes: declaration.attributes.clone(),
            visibility: declaration.visibility,
        }
        .item(ItemKind::Trait(hir::Trait {
            generics,
            supertraits,
            associated_types: Arr::from_vec(associated_types),
            methods: Arr::from_vec(methods),
            laws: Arr::new(),
        }));
        self.hir.insert_item(item);
        Some(def)
    }

    fn implementation(
        &mut self,
        viewer: Viewer,
        span: Span,
        declaration: &ImplDeclaration,
    ) -> Option<DefId> {
        let def = self.definition(viewer.file, span, &SharedStr::new(""))?;

        let mut head = type_head_generics(&declaration.receiver, span);
        for parameter in &mut head {
            let bounded = declaration
                .head_bounds
                .iter()
                .find(|it| it.name.as_str() == parameter.name.as_str());
            if let Some(bounded) = bounded {
                parameter.bounds = bounded.bounds.clone();
                parameter.lifetime_bounds = bounded.lifetime_bounds.clone();
            }
        }
        let mut lowerer = Lowerer::new(self, viewer, def, Vec::new());
        let generics = lowerer.generics_of(head, &Arr::new(), &declaration.generics);
        let receiver = lowerer.lower_type(&declaration.receiver);
        let traits = lowerer.types(&declaration.traits);
        let associated_types: Vec<_> = declaration
            .associated_types
            .iter()
            .map(|associated| hir::AssociatedType {
                name: associated.name.clone(),
                r#type: lowerer.lower_type(&associated.ty),
            })
            .collect();
        let outer: Vec<ScopedGeneric> = lowerer.generics.clone();

        let members = self.members(viewer, &declaration.members, &outer);

        let item = Declared {
            def,
            span,
            attributes: declaration.attributes.clone(),
            visibility: Visibility::default(),
        }
        .item(ItemKind::Implementation(hir::Implementation {
            generics,
            receiver,
            constness: declaration.constness,
            traits,
            associated_types: Arr::from_vec(associated_types),
            members,
        }));
        self.hir.insert_item(item);
        Some(def)
    }

    /// The methods of an impl block, lowered with the generics of the block in scope.
    fn members(
        &mut self,
        viewer: Viewer,
        members: &[StatementId],
        outer: &[ScopedGeneric],
    ) -> Arr<DefId> {
        let krate = self.krate;
        let mut lowered = Vec::new();
        for member in members {
            let Ok(statement) = krate.statements().get(*member) else {
                continue;
            };
            let StatementKind::Function(function) = &statement.kind else {
                continue;
            };
            let Ok(function) = krate.functions().get(*function) else {
                continue;
            };
            let signature = &function.signature;
            let Some(owner) = self.definition(viewer.file, signature.span, &signature.name.str)
            else {
                continue;
            };
            lowered.push(owner);
            Lowerer::lower_function(
                self,
                FunctionSource {
                    owner,
                    viewer,
                    signature,
                    body: Some(function.body),
                    foreign: None,
                    span: statement.span,
                    outer: outer.to_vec(),
                    declares_head: false,
                },
            );
        }
        Arr::from_vec(lowered)
    }

    /// `const NAME [type] := value`, the only form a package has (GRAMMAR 2.5).
    fn global(&mut self, viewer: Viewer, span: Span, declare: &ast::Declare) {
        let DeclareKind::Variable(name) = &declare.pattern.kind else {
            self.not_lowered("destructuring constant", span);
            return;
        };
        let Some(def) = self.definition(viewer.file, name.span, &name.str) else {
            return;
        };

        let mut lowerer = Lowerer::new(self, viewer, def, Vec::new());
        let r#type = declare
            .pattern
            .ty
            .as_ref()
            .map(|node| lowerer.lower_type(node));
        let value = lowerer.standalone_body(BodyKind::Constant, declare.right, &[], span);
        let mutable = mutability(declare.pattern.modifier);

        let item = Declared {
            def,
            span,
            attributes: declare.attributes.clone(),
            visibility: declare.visibility,
        }
        .item(ItemKind::Global(hir::Global {
            r#type,
            mutable,
            value,
        }));
        self.hir.insert_item(item);
    }
}
