//! Enums as typeck sees them (GRAMMAR 2.7): their variants, and which variant a path names.

use collect::DefId;
use hir::{ItemKind, LanguageItem, Resolution, VariantShape};
use thir::{Exit, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::Span,
};
use vocab::Ident;

use crate::{Checker, traits::names_of};

/// A variant as a path names it.
pub(crate) struct VariantName {
    pub(crate) enumeration: DefId,
    pub(crate) name: String,
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The variants of an enum, or `None` when it cannot be typed. Like [`Checker::structure_of`].
    pub(crate) fn enum_of(&mut self, def: DefId) -> Option<thir::Enum> {
        if let Some(enumeration) = self.enumerations.get(&def) {
            return enumeration.clone();
        }
        let item = self.item_of(def)?;
        let ItemKind::Enum(declaration) = &item.kind else {
            return None;
        };
        let reported = self.faults.len();
        let scope = vec![(def, names_of(&declaration.generics))];
        let mut enumeration =
            self.with_parameters(scope, |checker| checker.enumeration(declaration, item.span));
        if def.krate() != self.thir.krate() && self.faults.len() > reported {
            self.faults.truncate(reported);
            enumeration = None;
        }
        self.enumerations.insert(def, enumeration.clone());
        enumeration
    }

    fn enumeration(&mut self, declaration: &hir::Enum, span: Span) -> Option<thir::Enum> {
        let generics = self.type_parameters(&declaration.generics, span)?;
        if self
            .parameter_bounds(&declaration.generics)
            .iter()
            .any(|bounds| !bounds.traits.is_empty())
        {
            return self.unsupported("a bound on a type parameter of an enum", span);
        }
        if declaration.semantics == ast::Semantics::Shared {
            return self.unsupported("`shared enum`", span);
        }
        if declaration.view == ast::ViewKind::View {
            return self.unsupported("a view enum", span);
        }
        if declaration.representation.is_some()
            || declaration
                .variants
                .iter()
                .any(|variant| variant.discriminant.is_some())
        {
            return self.unsupported("an enum with values", span);
        }
        let variants = declaration
            .variants
            .iter()
            .map(|variant| {
                let fields: Vec<_> = match &variant.shape {
                    VariantShape::Unit => Vec::new(),
                    VariantShape::Tuple(items) => items
                        .iter()
                        .enumerate()
                        .map(|(position, item)| thir::Field {
                            name: Ident::new(
                                &mut SharedStrFactory::default(),
                                &position.to_string(),
                                item.r#type.span,
                            ),
                            r#type: self.lower_type(&item.r#type, None),
                        })
                        .collect(),
                    VariantShape::Named(fields) => fields
                        .iter()
                        .map(|field| thir::Field {
                            name: field.name.clone(),
                            r#type: self.lower_type(&field.r#type, None),
                        })
                        .collect(),
                };
                let passes = variant.attributes.iter().any(is_pass);
                thir::Variant {
                    name: variant.name.clone(),
                    fields: Arr::from_vec(fields),
                    exit: if passes { Exit::Passes } else { Exit::Stays },
                }
            })
            .collect();
        Some(thir::Enum {
            generics,
            variants: Arr::from_vec(variants),
        })
    }

    fn is_enum(&self, def: DefId) -> bool {
        matches!(
            self.item_of(def).map(|item| &item.kind),
            Some(ItemKind::Enum(_))
        )
    }

    /// The variant that `path` names: `Shape.Empty`, an imported one, or `Some`, `None`, `Ok` and `Err`.
    pub(crate) fn variant_named(&self, path: &hir::Path) -> Option<VariantName> {
        let language = |def: Option<DefId>, name: &str| {
            Some(VariantName {
                enumeration: def?,
                name: name.to_string(),
            })
        };
        match (path.resolution, &*path.tail) {
            (Resolution::Language(item), []) => match item {
                LanguageItem::OptionSome => language(self.language.option, "Some"),
                LanguageItem::OptionNone => language(self.language.option, "None"),
                LanguageItem::ResultOk => language(self.language.result, "Ok"),
                LanguageItem::ResultErr => language(self.language.result, "Err"),
                _ => None,
            },
            (Resolution::Definition(def), [variant]) if self.is_enum(def) => {
                language(Some(def), variant.name.as_str())
            }
            (Resolution::Definition(def), []) => self.variant_of(def),
            _ => None,
        }
    }

    /// The variant that `def` is, when it is one.
    pub(crate) fn variant_of(&self, def: DefId) -> Option<VariantName> {
        let definition = self.definition(def)?;
        let enumeration = definition.parent().filter(|parent| self.is_enum(*parent))?;
        Some(VariantName {
            enumeration,
            name: definition.name().to_string(),
        })
    }

    /// The `Option` of `inner`, which `?inner` is.
    pub(crate) fn optional(&mut self, inner: TypeId, span: Span) -> TypeId {
        let Some(option) = self.language.option else {
            return self.unsupported_type("`?T` without `Option`", span);
        };
        if inner == TypeId::ERROR {
            return TypeId::ERROR;
        }
        self.thir.intern(thir::Type::Named {
            def: option,
            arguments: Arr::from_vec(vec![inner]),
        })
    }
}

fn is_pass(attribute: &ast::Attribute) -> bool {
    &*attribute.name == "pass"
}
