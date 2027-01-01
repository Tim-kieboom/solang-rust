//! Implicit traits (GRAMMAR 5.14): the traits a type declaration has without an impl, and the attributes that
//! say otherwise. Nothing is added to the program: typeck says that a type has the trait, and mono runs the
//! default body of a method that no impl writes.

use ast::{AliasKind, ArrayKind, Attribute, AttributeTokenKind, Mutable};
use collect::DefId;
use hir::{ItemKind, VariantShape};
use thir::{Type, TypeId};
use utils::span::Span;

use crate::{Checker, STANDARD_CRATE, TypeFaultKind};

/// How deep the children of a type are followed; a generic type whose arguments grow has no end.
const DEEPEST: usize = 32;

const NO: &str = "no";
const SKIP: &str = "skip";
const DEBUG: &str = "debug";
const IMPLICIT: &str = "implicit";

/// What a value of a type holds, with the attributes written on it.
struct Child<'a> {
    r#type: TypeId,
    attributes: &'a [Attribute],
}

/// The names between the parentheses: the last one of each path.
fn names(attribute: &Attribute) -> impl Iterator<Item = (&str, Span)> {
    let tokens = attribute.arguments.as_deref().unwrap_or_default();
    tokens.iter().enumerate().filter_map(|(position, token)| {
        let in_path = tokens
            .get(position + 1)
            .is_some_and(|next| next.kind == AttributeTokenKind::Dot);
        let separator = matches!(
            token.kind,
            AttributeTokenKind::Comma | AttributeTokenKind::Dot
        );
        (!in_path && !separator).then(|| (&*token.text, token.span))
    })
}

fn called<'a>(attributes: &'a [Attribute], name: &str) -> impl Iterator<Item = &'a Attribute> {
    attributes.iter().filter(move |it| &*it.name == name)
}

/// Whether one of the `name(..)` attributes names `what`.
fn lists(attributes: &[Attribute], name: &str, what: &str) -> bool {
    called(attributes, name).any(|attribute| names(attribute).any(|(it, _)| it == what))
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    fn of_standard(&self, def: DefId) -> bool {
        self.program
            .crates
            .get(def.krate())
            .is_some_and(|map| &**map.crate_name() == STANDARD_CRATE)
    }

    /// Every trait that `std` marks implicit.
    pub(crate) fn implicit_traits(&self) -> Vec<DefId> {
        let mut found: Vec<DefId> = self
            .program
            .crates
            .iter()
            .filter(|map| &**map.crate_name() == STANDARD_CRATE)
            .filter_map(|map| (self.hir_of)(map.krate()))
            .flat_map(|hir| hir.items())
            .filter(|item| matches!(item.kind, ItemKind::Trait(_)))
            .filter(|item| called(&item.attributes, IMPLICIT).next().is_some())
            .map(|item| item.def)
            .collect();
        found.sort();
        found
    }

    /// Whether `r#type` has `r#trait` without an impl: the trait is implicit for its kind, nothing excludes
    /// it, and every child has it.
    pub(crate) fn implicitly(&mut self, r#type: TypeId, r#trait: DefId) -> bool {
        if Some(r#trait) == self.language.display && self.displays_value(r#type) {
            return true;
        }
        let Some(item) = self.item_of(r#trait) else {
            return false;
        };
        let ItemKind::Trait(declaration) = &item.kind else {
            return false;
        };
        let Some(implicit) = called(&item.attributes, IMPLICIT).next() else {
            return false;
        };
        if !self.of_standard(r#trait) {
            return false;
        }
        // a body is generated for a struct, and `eq`, `hash` and `debug` for an enum too; `.copy` of anything else needs
        // none
        let has_methods = !declaration.methods.is_empty();
        let (def, arguments) = match self.thir.types().get(r#type) {
            Type::Named { def, arguments } => (*def, arguments.to_vec()),
            other => {
                let parts = match other {
                    Type::Tuple(parts) => parts.to_vec(),
                    Type::Array {
                        kind: ArrayKind::Fixed(_) | ArrayKind::Dynamic,
                        element,
                    }
                    | Type::Counted { element, .. } => vec![*element],
                    Type::Reference {
                        mutable: Mutable::Immut,
                        ..
                    } => Vec::new(),
                    _ => return false,
                };
                // a tuple is compared and written part by part, and so is what holds no method to write
                let generated = [
                    self.language.clone,
                    self.language.debug,
                    self.language.partial_eq,
                    self.language.hash,
                ]
                .contains(&Some(r#trait));
                let by_parts = matches!(other, Type::Tuple(_))
                    && implicit.arguments.is_none()
                    && (generated || !has_methods);
                return (by_parts || Some(r#trait) == self.language.clone)
                    && self.all_have(r#type, r#trait, &parts);
            }
        };
        // a `str` is over a `[]u8`, which no impl says anything of: its copy allocates (`copyStr`)
        if Some(def) == self.language.str && Some(r#trait) == self.language.clone {
            return true;
        }
        let Some(declared) = self.item_of(def) else {
            return false;
        };
        let kind = match &declared.kind {
            ItemKind::Struct(_) => "struct",
            ItemKind::Enum(_) => "enum",
            ItemKind::Alias(alias) if alias.alias == AliasKind::Distinct => "distinct",
            _ => return false,
        };
        if implicit.arguments.is_some() && !names(implicit).any(|(it, _)| it == kind) {
            return false;
        }
        let Some(name) = self
            .definition(r#trait)
            .map(|it| String::from(&**it.name()))
        else {
            return false;
        };
        if self.switched_off(def) || lists(&declared.attributes, NO, &name) {
            return false;
        }
        let children = self.children(r#type);
        if has_methods {
            // what is skipped or replaced is not built into the generated bodies: rather no impl than one
            // that compares a skipped field or writes a secret
            let replaced = Some(r#trait) == self.language.debug && has_debug_attribute(declared);
            let skipped = children
                .iter()
                .any(|child| lists(child.attributes, SKIP, &name));
            let generated = [
                self.language.debug,
                self.language.partial_eq,
                self.language.hash,
            ]
            .contains(&Some(r#trait));
            // a `distinct` type is compared as what it is made of; how one is written is not decided
            let forwarded = kind == "distinct" && Some(r#trait) != self.language.debug;
            if !(kind == "struct" || kind == "enum" && generated || forwarded)
                || replaced
                || skipped
            {
                return false;
            }
        }
        // a dependent is implicit only next to what it depends on: a written one may not agree
        if self
            .with_supertraits(&[r#trait])
            .into_iter()
            .skip(1)
            .any(|it| self.has_written_impl(r#type, it) || !self.implicitly(r#type, it))
        {
            return false;
        }
        let mut parts: Vec<TypeId> = children
            .iter()
            .filter(|child| !lists(child.attributes, SKIP, &name))
            .map(|child| child.r#type)
            .collect();
        // what a type of `std` holds is not all written in its fields
        if self.of_standard(def) {
            parts.extend(arguments);
        }
        self.all_have(r#type, r#trait, &parts)
    }

    /// Whether all of `parts` have `r#trait`, where `whole`, which holds them, is taken to have it.
    fn all_have(&mut self, whole: TypeId, r#trait: DefId, parts: &[TypeId]) -> bool {
        if self.assumed.contains(&(whole, r#trait)) {
            return true;
        }
        if self.assumed.len() >= DEEPEST {
            return false;
        }
        self.assumed.push((whole, r#trait));
        let all = parts.iter().all(|&part| self.child_has(part, r#trait));
        self.assumed.pop();
        all
    }

    /// Whether a child of a type lets the type have `r#trait`: it has it, or it is a `&T` that is compared by
    /// what it refers to. `&T` itself still has no `PartialEq` for a bound to ask for (O163).
    fn child_has(&mut self, part: TypeId, r#trait: DefId) -> bool {
        if self.satisfies(part, r#trait) {
            return true;
        }
        let Type::Reference {
            mutable: Mutable::Immut,
            inner,
        } = *self.thir.types().get(part)
        else {
            return false;
        };
        // `PartialEq`, and `Eq` and `Hash` that build on it
        self.language
            .partial_eq
            .is_some_and(|equals| self.with_supertraits(&[r#trait]).contains(&equals))
            && self.child_has(inner, r#trait)
    }

    /// The fields of a struct, the payload of every variant of an enum, or the base of a `distinct` type.
    fn children(&mut self, r#type: TypeId) -> Vec<Child<'a>> {
        let parts = self.parts(r#type);
        let Type::Named { def, .. } = self.thir.types().get(r#type) else {
            return Vec::new();
        };
        let attributes: Vec<&'a [Attribute]> = match self.item_of(*def).map(|item| &item.kind) {
            Some(ItemKind::Struct(it)) => it.fields.iter().map(|it| &*it.attributes).collect(),
            Some(ItemKind::Enum(it)) => it
                .variants
                .iter()
                .flat_map(|variant| -> Vec<&'a [Attribute]> {
                    match &variant.shape {
                        VariantShape::Unit => Vec::new(),
                        VariantShape::Tuple(items) => {
                            items.iter().map(|it| &*it.attributes).collect()
                        }
                        VariantShape::Named(fields) => {
                            fields.iter().map(|_| Default::default()).collect()
                        }
                    }
                })
                .collect(),
            _ => Vec::new(),
        };
        parts
            .into_iter()
            .enumerate()
            .map(|(position, r#type)| Child {
                r#type,
                attributes: attributes.get(position).copied().unwrap_or_default(),
            })
            .collect()
    }

    /// Whether the crate of `def` says `#![implicit(none)]`.
    fn switched_off(&self, def: DefId) -> bool {
        (self.hir_of)(def.krate())
            .is_some_and(|hir| lists(hir.inner_attributes(), IMPLICIT, "none"))
    }

    /// Reports an empty impl of an implicit trait for a type with a child that lacks it: written, it is
    /// strict.
    pub(crate) fn parts_derive(
        &mut self,
        implementation: &hir::Implementation,
        receiver: TypeId,
        r#trait: DefId,
        span: Span,
    ) {
        if !implementation.members.is_empty() || !self.implicit_traits().contains(&r#trait) {
            return;
        }
        // `std` says what its own types have: a `str` is `Eq` by its `eq`, whatever its bytes are behind
        if matches!(self.thir.types().get(receiver), Type::Named { def, .. } if self.of_standard(*def))
        {
            return;
        }
        let bounds = self.parameter_bounds(&implementation.generics).into();
        let outer = std::mem::replace(&mut self.bounds, bounds);
        let name = self.name_of(r#trait);
        let lacking = self
            .children(receiver)
            .into_iter()
            .filter(|child| !lists(child.attributes, SKIP, &name))
            .map(|child| child.r#type)
            .find(|&part| !self.satisfies(part, r#trait));
        if let Some(part) = lacking {
            let r#type = self.type_name(receiver).into();
            let part = self.type_name(part).into();
            self.report(TypeFaultKind::CannotDerive { r#type, part }, span);
        }
        self.bounds = outer;
    }

    /// The attributes of implicit traits that are written wrong, of the items of the crate that is checked.
    pub(crate) fn implicit_attributes(&mut self, hir: &'a hir::Hir) {
        for attribute in called(hir.inner_attributes(), IMPLICIT) {
            let mut written = names(attribute).peekable();
            if written.peek().is_none() {
                let name = "".into();
                self.report(
                    TypeFaultKind::UnknownImplicitArgument { name },
                    attribute.span,
                );
            }
            for (name, span) in written.filter(|(name, _)| *name != "none") {
                let name = name.into();
                self.report(TypeFaultKind::UnknownImplicitArgument { name }, span);
            }
        }
        let mut items: Vec<_> = hir.items().collect();
        items.sort_by_key(|item| item.def);
        for item in items {
            match &item.kind {
                ItemKind::Trait(_) => self.implicit_marker(item),
                ItemKind::Struct(_) | ItemKind::Enum(_) | ItemKind::Alias(_) => {
                    self.type_attributes(item);
                }
                _ => (),
            }
        }
    }

    fn implicit_marker(&mut self, item: &'a hir::Item) {
        for attribute in called(&item.attributes, IMPLICIT) {
            if !self.of_standard(item.def) {
                self.report(TypeFaultKind::ImplicitOutsideStd, attribute.span);
            }
            for (name, span) in names(attribute) {
                if !["struct", "enum", "distinct"].contains(&name) {
                    let name = name.into();
                    self.report(TypeFaultKind::UnknownImplicitArgument { name }, span);
                }
            }
        }
    }

    fn type_attributes(&mut self, item: &'a hir::Item) {
        for (place, attributes) in attribute_places(item) {
            for attribute in attributes.iter().filter(|it| {
                let name = &*it.name;
                name == NO || name == SKIP
            }) {
                for (name, span) in names(attribute) {
                    if !self.names_a_trait(item.def, span, name) {
                        let name = name.into();
                        self.report(TypeFaultKind::UnknownTrait { name }, span);
                    }
                }
            }
            for attribute in called(attributes, DEBUG) {
                let skipped = place == Place::Part && lists(attributes, SKIP, "Debug");
                if skipped || lists(&item.attributes, NO, "Debug") || self.writes_debug(item.def) {
                    self.report(TypeFaultKind::UnusedDebugAttribute, attribute.span);
                }
            }
        }
    }

    fn names_a_trait(&mut self, from: DefId, at: Span, name: &str) -> bool {
        let found: Vec<DefId> = self
            .program
            .crates
            .iter()
            .filter_map(|map| (self.hir_of)(map.krate()))
            .flat_map(|hir| hir.items())
            .filter(|item| matches!(item.kind, ItemKind::Trait(_)))
            .map(|item| item.def)
            .filter(|&def| self.definition(def).is_some_and(|it| &**it.name() == name))
            .collect();
        let implicit = self.implicit_traits();
        found
            .into_iter()
            .any(|def| implicit.contains(&def) || self.in_scope(from, at, def))
    }

    /// Whether an impl writes the `Debug` of `def`.
    fn writes_debug(&mut self, def: DefId) -> bool {
        let Some(debug) = self.language.debug else {
            return false;
        };
        self.implementations_of(debug)
            .iter()
            .any(|&(owner, implementation)| {
                !implementation.members.is_empty()
                    && implementation
                        .traits
                        .iter()
                        .any(|written| self.trait_of(written).is_some_and(|(it, _)| it == debug))
                    && matches!(
                        {
                            let receiver = self.implemented_type(owner, implementation);
                            self.thir.types().get(receiver)
                        },
                        Type::Named { def: found, .. } if *found == def
                    )
            })
    }
}

/// Where an attribute of a type declaration is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// on the type or a variant
    Whole,
    /// on a field or a payload type
    Part,
}

fn attribute_places(item: &hir::Item) -> Vec<(Place, &[Attribute])> {
    let mut places = vec![(Place::Whole, &*item.attributes)];
    match &item.kind {
        ItemKind::Struct(it) => {
            places.extend(it.fields.iter().map(|it| (Place::Part, &*it.attributes)));
        }
        ItemKind::Enum(it) => {
            for variant in &it.variants {
                places.push((Place::Whole, &*variant.attributes));
                if let VariantShape::Tuple(items) = &variant.shape {
                    places.extend(items.iter().map(|it| (Place::Part, &*it.attributes)));
                }
            }
        }
        _ => (),
    }
    places
}

fn has_debug_attribute(item: &hir::Item) -> bool {
    attribute_places(item)
        .into_iter()
        .any(|(_, attributes)| called(attributes, DEBUG).next().is_some())
}
