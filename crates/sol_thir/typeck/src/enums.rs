//! Enums as typeck sees them (GRAMMAR 2.7): their variants, and which variant a path names.

use collect::{DefId, DefKind};
use hir::{ItemKind, LanguageItem, Resolution, VariantShape};
use thir::{Exit, TypeId};
use utils::{
    collections::{
        array::Arr,
        shared_str::{SharedStr, SharedStrFactory},
    },
    span::Span,
};
use vocab::{Ident, InternalType, Literal};

use crate::items::TypeDefaults;
use crate::{Checker, TypeFaultKind, traits::names_of};

/// What the values of an enum with a table of them are.
#[derive(Clone, Copy)]
enum ValueKind {
    Text,
    Char,
    Bool,
}

/// A variant as a path names it.
pub(crate) struct VariantName {
    pub(crate) enumeration: DefId,
    pub(crate) name: SharedStr,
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
        let tag = self.written_tag(&item.attributes, declaration.variants.len());
        for variant in &*declaration.variants {
            self.no_condition(&variant.attributes);
        }
        let mut enumeration = self.with_parameters(scope, |checker| {
            checker.enumeration(declaration, tag, item.span)
        });
        if def.krate() != self.thir.krate() && self.faults.len() > reported {
            self.faults.truncate(reported);
            enumeration = None;
        }
        self.enumerations.insert(def, enumeration.clone());
        enumeration
    }

    fn enumeration(
        &mut self,
        declaration: &hir::Enum,
        tag: Option<u64>,
        span: Span,
    ) -> Option<thir::Enum> {
        let generics = self.type_parameters(&declaration.generics, TypeDefaults::Refused, span)?;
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
        let values = self.table_of_values(declaration, span)?;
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
            values,
            tag,
        })
    }

    /// Checks the values of an enum `as` text, `char` or `bool`: they are a table next to the type, so the tag
    /// is the compiler's and a variant is as without them (GRAMMAR 2.7). With an integer the value is the tag,
    /// which is not built.
    fn table_of_values(
        &mut self,
        declaration: &hir::Enum,
        span: Span,
    ) -> Option<Option<thir::EnumValues>> {
        let valued = declaration
            .variants
            .iter()
            .any(|variant| variant.discriminant.is_some());
        let Some(representation) = &declaration.representation else {
            return match valued {
                true => self.unsupported("an enum with values", span),
                false => Some(None),
            };
        };
        let representation = self.lower_type(representation, None);
        let of = match *self.thir.types().get(representation) {
            thir::Type::Primitive(InternalType::Char) => ValueKind::Char,
            thir::Type::Primitive(InternalType::Bool) => ValueKind::Bool,
            thir::Type::Reference {
                mutable: ast::Mutable::Immut,
                inner,
            } if matches!(*self.thir.types().get(inner), thir::Type::Named { def, .. }
                if Some(def) == self.language.str) =>
            {
                ValueKind::Text
            }
            _ => return self.unsupported("an enum with values", span),
        };

        let mut values: Vec<Literal> = Vec::new();
        for variant in declaration.variants.iter() {
            let name: Box<str> = (&*variant.name.str).into();
            let Some(body) = variant.discriminant else {
                let kind = TypeFaultKind::MissingEnumValue { variant: name };
                self.report(kind, variant.name.span);
                continue;
            };
            let value = self.body_of(body).map(|body| body.expression(body.value()));
            let value = match value.map(|value| (&value.kind, value.span)) {
                Some((hir::ExpressionKind::Literal(literal), span)) => Some((literal, span)),
                _ => None,
            };
            let fits = |literal: &Literal| {
                matches!(
                    (of, literal),
                    (ValueKind::Text, Literal::String(_))
                        | (ValueKind::Char, Literal::Char(_))
                        | (ValueKind::Bool, Literal::Bool(_))
                )
            };
            let Some((literal, at)) = value.filter(|(literal, _)| fits(literal)) else {
                return self.unsupported("this value of a variant", variant.name.span);
            };
            if values.contains(literal) {
                let kind = TypeFaultKind::DuplicateEnumValue { variant: name };
                self.report(kind, at);
            }
            values.push(literal.clone());
        }
        Some(Some(thir::EnumValues {
            r#type: representation,
            literals: Arr::from_vec(values),
        }))
    }

    /// The values of `type`, when it is an enum with a table of them.
    pub(crate) fn values_of(&mut self, r#type: TypeId) -> Option<thir::EnumValues> {
        match *self.thir.types().get(r#type) {
            thir::Type::Named { def, .. } if self.is_enum(def) => self.enum_of(def)?.values,
            _ => None,
        }
    }

    /// Whether `type` prints its value: an `as &str` enum is `Display` (GRAMMAR 2.7).
    pub(crate) fn displays_value(&mut self, r#type: TypeId) -> bool {
        self.values_of(r#type).is_some_and(|values| {
            matches!(
                self.thir.types().get(values.r#type),
                thir::Type::Reference { .. }
            )
        })
    }

    /// Whether `type` is an enum with values, or a reference to one. Not all that the values give it is built,
    /// so its absence is no fault of the program.
    pub(crate) fn has_values(&self, r#type: TypeId) -> bool {
        match *self.thir.types().get(r#type) {
            thir::Type::Reference { inner, .. } => self.has_values(inner),
            thir::Type::Named { def, .. } => matches!(
                self.item_of(def).map(|item| &item.kind),
                Some(ItemKind::Enum(declaration)) if declaration.representation.is_some()
            ),
            _ => false,
        }
    }

    pub(crate) fn is_enum(&self, def: DefId) -> bool {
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
                name: SharedStr::new(name),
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
            (Resolution::Definition(def), [variant]) if self.is_enum(def) => Some(VariantName {
                enumeration: def,
                name: variant.name.str.clone(),
            }),
            (Resolution::Definition(def), []) => self.variant_of(def),
            _ => None,
        }
    }

    /// The variant that `def` is, when it is one.
    pub(crate) fn variant_of(&self, def: DefId) -> Option<VariantName> {
        let definition = self.definition(def)?;
        // a function of an enum is a member of it as a variant is
        if definition.kind() != DefKind::Variant {
            return None;
        }
        let enumeration = definition.parent().filter(|parent| self.is_enum(*parent))?;
        Some(VariantName {
            enumeration,
            name: definition.name().clone(),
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
