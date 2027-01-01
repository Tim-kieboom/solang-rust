//! Enum values: making a variant, the pattern of one, `is` and `?`.

use ast::IsKind;
use collect::DefId;
use thir::{
    Argument, Conversion, ConversionBy, Exit, ExpressionKind, PatternKind, TryExit, TryPayload,
    Type, TypeId,
};
use utils::{collections::array::Arr, span::Span};
use vocab::Ident;

use super::{Asker, BodyChecker, Typed, call::Parameter, pattern::Tested};
use crate::{
    TypeFaultKind,
    enums::VariantName,
    infer::{Class, Shape, Variable},
};

/// A `.Variant(..)` whose enum is not known yet.
pub(super) struct DotVariant<'a> {
    node: thir::ExpressionId,
    variable: Variable,
    name: &'a Ident,
    arguments: &'a [hir::Argument],
    values: Vec<Typed>,
    span: Span,
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// `Shape.Empty`, `Shape.Circle(1)`, `Some(x)`
    pub(super) fn variant(
        &mut self,
        named: VariantName,
        arguments: &[hir::Argument],
        span: Span,
    ) -> Typed {
        let values = self.values(arguments);
        if arguments.is_empty() && self.payload_is_open(&named) {
            return self.made_later(named, span);
        }
        let (kind, result) = self.made(named, arguments, &values, None, span);
        self.node(kind, span, result)
    }

    /// Whether the one payload of the variant `named` is a type parameter of the enum, so that only what the
    /// value is used as says whether it is `none` and can be left out.
    fn payload_is_open(&mut self, named: &VariantName) -> bool {
        let Some(enumeration) = self.checker.enum_of(named.enumeration) else {
            return false;
        };
        let variant = enumeration
            .variants
            .iter()
            .find(|variant| variant.name.str == named.name);
        matches!(
            variant.map(|variant| &*variant.fields),
            Some([field]) if is_position(field.name.as_str())
                && matches!(
                    self.checker.thir.types().get(field.r#type),
                    Type::Parameter { .. }
                )
        )
    }

    /// `Ok`, which is made like a `.Variant` once the enum's type arguments are known.
    fn made_later(&mut self, named: VariantName, span: Span) -> Typed {
        let count = self
            .checker
            .enum_of(named.enumeration)
            .map_or(0, |enumeration| enumeration.generics.len());
        let variables = self.type_variables(count);
        let variable = self.enum_type(named.enumeration, variables);
        let (node, variable) = self.node(ExpressionKind::Error, span, variable);
        self.bare_variants.push((node, variable, named, span));
        (node, variable)
    }

    fn finish_bare_variants(&mut self) {
        for (node, variable, named, span) in std::mem::take(&mut self.bare_variants) {
            let (kind, _) = self.made(named, &[], &[], Some(variable), span);
            self.body.set_expression_kind(node, kind);
        }
    }

    /// `.Empty`, `.Circle(1)`: the node is written once the enum is known.
    pub(super) fn dot_variant(
        &mut self,
        name: &'a Ident,
        arguments: &'a [hir::Argument],
        span: Span,
    ) -> Typed {
        let values = self.values(arguments);
        let variable = self.inference.unknown(Class::Any);
        let (node, variable) = self.node(ExpressionKind::Error, span, variable);
        self.dot_variants.push(DotVariant {
            node,
            variable,
            name,
            arguments,
            values,
            span,
        });
        (node, variable)
    }

    pub(super) fn values(&mut self, arguments: &[hir::Argument]) -> Vec<Typed> {
        arguments
            .iter()
            .map(|argument| self.expression(argument.value))
            .collect()
    }

    /// Makes each `.Variant` whose enum is known, which can make that of another one known.
    pub(super) fn finish_dot_variants(&mut self) {
        let mut waiting = std::mem::take(&mut self.dot_variants);
        loop {
            let count = waiting.len();
            waiting.retain(|dot| !self.make_dot_variant(dot));
            if waiting.len() == count {
                break;
            }
        }
        // after those, which can be what says what a bare one is
        self.finish_bare_variants();
        for dot in waiting {
            if !self.inference.is_error(dot.variable) {
                // a type that is known and no enum, or none
                let kind = match self.inference.known_type(dot.variable) {
                    Some(r#type) => TypeFaultKind::MismatchedTypes {
                        expected: format!("`{}`", self.type_name(r#type)).into(),
                        found: format!("a variant `.{}`", &*dot.name.str).into(),
                    },
                    None => TypeFaultKind::CannotInfer,
                };
                self.fault(kind, dot.span);
            }
        }
    }

    /// Gives whether the enum was known.
    fn make_dot_variant(&mut self, dot: &DotVariant<'a>) -> bool {
        let Some((enumeration, _)) = self
            .inference
            .named(dot.variable, self.checker.thir.types())
        else {
            return false;
        };
        let named = VariantName {
            enumeration,
            name: dot.name.str.clone(),
        };
        let expected = Some(dot.variable);
        let (kind, _) = self.made(named, dot.arguments, &dot.values, expected, dot.span);
        self.body.set_expression_kind(dot.node, kind);
        true
    }

    /// The variant `named` made of the typed `values`, and its type, which is `expected` when that is known.
    fn made(
        &mut self,
        named: VariantName,
        arguments: &[hir::Argument],
        values: &[Typed],
        expected: Option<Variable>,
        span: Span,
    ) -> (ExpressionKind, Variable) {
        let failed = |checker: &mut Self| {
            let variable = checker.inference.known(TypeId::ERROR);
            (ExpressionKind::Error, variable)
        };
        let Some(enumeration) = self.checker.enum_of(named.enumeration) else {
            self.unsupported("a variant of this type", span);
            return failed(self);
        };
        let Some((position, variant)) = enumeration
            .variants
            .iter()
            .enumerate()
            .find(|(_, variant)| variant.name.str == named.name)
        else {
            // `Enum.tryFrom(x)` and `Enum.VARIANTS` read like variants
            if &*named.name == "VARIANTS"
                && arguments.is_empty()
                && let Some(listed) = self.variants_list(named.enumeration, span)
            {
                return listed;
            }
            let from_values = &*named.name == "tryFrom";
            let enum_type = self.checker.thir.intern(Type::named(named.enumeration));
            if from_values && self.checker.has_values(enum_type) {
                self.unsupported("what the values of an enum give", span);
                return failed(self);
            }
            let name = (&*named.name).into();
            let on = self.checker.name_of(named.enumeration);
            self.fault(TypeFaultKind::UnknownItem { name, on }, span);
            return failed(self);
        };
        let variables = self.type_variables(enumeration.generics.len());
        // fields with names are given by name
        if variant
            .fields
            .iter()
            .any(|field| !is_position(field.name.as_str()))
        {
            for argument in arguments.iter().filter(|argument| argument.name.is_none()) {
                let value = self.source.expression(argument.value).span;
                let name = variant.name.as_str().into();
                self.fault(TypeFaultKind::StructPositionalArg { name }, value);
            }
        }
        let parameters: Vec<_> = variant
            .fields
            .iter()
            .map(|field| Parameter {
                name: field.name.clone(),
                r#type: self.instantiate(field.r#type, &variables),
                has_default: false,
            })
            .collect();
        let result = self.enum_type(named.enumeration, variables);
        if let Some(expected) = expected {
            self.coerce(result, expected, Asker::Nothing, span);
        }
        let fields = match self.none_payload(&parameters, arguments, span) {
            Some(payload) => Arr::from_vec(vec![payload]),
            None => self.match_arguments(None, &parameters, arguments, values, span),
        };
        if !enumeration.generics.is_empty() {
            self.variants.push((result, span));
        }
        let kind = ExpressionKind::Variant {
            variant: position,
            name: variant.name.clone(),
            fields,
        };
        (kind, result)
    }

    /// `E.VARIANTS`, a `&'static [..]E`, or `None` when a variant of `E` has a payload.
    fn variants_list(&mut self, def: DefId, span: Span) -> Option<(ExpressionKind, Variable)> {
        let enumeration = self.checker.enum_of(def)?;
        if enumeration
            .variants
            .iter()
            .any(|variant| !variant.fields.is_empty())
        {
            return None;
        }
        if !enumeration.generics.is_empty() {
            self.unsupported("the variants of a generic enum", span);
            let failed = self.inference.known(TypeId::ERROR);
            return Some((ExpressionKind::Error, failed));
        }
        let element = self.checker.thir.intern(Type::named(def));
        let items = self.checker.thir.intern(Type::Array {
            kind: ast::ArrayKind::Unsized,
            element,
        });
        let list = self.checker.thir.intern(Type::Reference {
            mutable: ast::Mutable::Immut,
            inner: items,
        });
        let kind = ExpressionKind::Variants(enumeration.variants.len());
        Some((kind, self.inference.known(list)))
    }

    /// The `()` of a variant whose payload is `none`, which is written without it (GRAMMAR 5.1).
    fn none_payload(
        &mut self,
        parameters: &[Parameter],
        arguments: &[hir::Argument],
        span: Span,
    ) -> Option<Argument> {
        let [parameter] = parameters else {
            return None;
        };
        if !arguments.is_empty() || !is_position(parameter.name.as_str()) {
            return None;
        }
        let none = self.primitive(vocab::InternalType::None);
        // one that nothing decides is what is left out
        if self.inference.is_open(parameter.r#type) {
            let found = self.inference.known(none);
            self.coerce(parameter.r#type, found, Asker::Nothing, span);
        }
        if self.inference.known_type(parameter.r#type) != Some(none) {
            return None;
        }
        let (value, _) = self.typed(ExpressionKind::Unit, span, none);
        Some(Argument {
            index: 0,
            name: parameter.name.clone(),
            value,
        })
    }

    /// The type of the enum `def` with `arguments`.
    pub(super) fn enum_type(&mut self, def: collect::DefId, arguments: Vec<Variable>) -> Variable {
        if arguments.is_empty() {
            let r#type = self.checker.thir.intern(Type::named(def));
            return self.inference.known(r#type);
        }
        self.inference.structure(Shape::Named(def), arguments)
    }

    pub(super) fn variant_pattern(
        &mut self,
        path: &hir::Path,
        inferred: bool,
        fields: Option<&hir::PatternFields>,
        tested: &Tested,
        span: Span,
    ) -> PatternKind {
        let named = if inferred {
            // `.Some`: the enum is that of the value
            self.inference
                .named(tested.variable, self.checker.thir.types())
                .zip(path.tail.last())
                .map(|((enumeration, _), name)| VariantName {
                    enumeration,
                    name: name.name.str.clone(),
                })
        } else {
            self.checker.variant_named(path)
        };
        let found = named.and_then(|named| {
            let enumeration = self.checker.enum_of(named.enumeration)?;
            Some((named, enumeration))
        });
        let Some((named, enumeration)) = found else {
            if !self.inference.is_error(tested.variable) {
                self.unsupported("this pattern", span);
            }
            self.skip_fields(fields);
            return PatternKind::Error;
        };

        let variables = self.type_variables(enumeration.generics.len());
        let expected = self.enum_type(named.enumeration, variables.clone());
        self.coerce(tested.variable, expected, Asker::Nothing, span);
        let Some((position, variant)) = enumeration
            .variants
            .iter()
            .enumerate()
            .find(|(_, variant)| variant.name.str == named.name)
        else {
            let name = (&*named.name).into();
            let on = self.checker.name_of(named.enumeration);
            self.fault(TypeFaultKind::UnknownItem { name, on }, span);
            self.skip_fields(fields);
            return PatternKind::Error;
        };

        let mut patterns = Vec::new();
        let Some(fields) = fields else {
            return PatternKind::Variant {
                variant: position,
                name: variant.name.clone(),
                fields: Arr::new(),
            };
        };
        for (at, field) in fields.fields.iter().enumerate() {
            let pattern_span = self.source.pattern(field.pattern).span;
            let index = match &field.name {
                Some(name) => variant
                    .fields
                    .iter()
                    .position(|it| it.name.as_str() == name.as_str()),
                None => Some(at).filter(|at| *at < variant.fields.len()),
            };
            let declared = index.and_then(|index| variant.fields.get(index));
            let (Some(index), Some(declared)) = (index, declared) else {
                let kind = match &field.name {
                    Some(name) => TypeFaultKind::UnknownItem {
                        name: name.as_str().into(),
                        on: variant.name.as_str().into(),
                    },
                    None => TypeFaultKind::UnexpectedArgument {
                        takes: variant.fields.len(),
                    },
                };
                self.fault(kind, pattern_span);
                self.skip_pattern(field.pattern);
                continue;
            };
            if field.name.is_none() && !is_position(declared.name.as_str()) {
                self.fault(TypeFaultKind::PositionalNamedField, pattern_span);
            }
            let variable = self.instantiate(declared.r#type, &variables);
            let inside = Tested {
                variable,
                reference: tested.reference,
            };
            patterns.push((index, self.pattern(field.pattern, &inside)));
        }
        let left_out = (0..)
            .zip(&*variant.fields)
            .find(|(index, _)| !patterns.iter().any(|(given, _)| given == index));
        if !fields.rest.is_present()
            && let Some((_, field)) = left_out
        {
            let name = field.name.as_str().into();
            self.fault(TypeFaultKind::MissingPatternField { name }, span);
        }
        PatternKind::Variant {
            variant: position,
            name: variant.name.clone(),
            fields: Arr::from_vec(patterns),
        }
    }

    fn skip_fields(&mut self, fields: Option<&hir::PatternFields>) {
        for field in fields.iter().flat_map(|fields| fields.fields.iter()) {
            self.skip_pattern(field.pattern);
        }
    }

    /// Types a pattern that nothing can be said of, so that its names are declared.
    fn skip_pattern(&mut self, pattern: hir::PatternId) {
        let variable = self.inference.known(TypeId::ERROR);
        let tested = Tested {
            variable,
            reference: None,
        };
        self.pattern(pattern, &tested);
    }

    /// `value is pattern`
    pub(super) fn is(
        &mut self,
        value: hir::ExpressionId,
        pattern: hir::PatternId,
        kind: IsKind,
        span: Span,
    ) -> Typed {
        let (value, variable) = self.expression(value);
        let tested = self.tested(variable);
        if kind == IsKind::IsNot && self.binds_names(pattern) {
            let span = self.source.pattern(pattern).span;
            self.fault(TypeFaultKind::BindingInNegatedPattern, span);
        }
        let pattern = self.pattern(pattern, &tested);
        let bool = self.primitive(vocab::InternalType::Bool);
        let kind = ExpressionKind::Is {
            value,
            pattern,
            kind,
        };
        self.typed(kind, span, bool)
    }

    fn binds_names(&self, id: hir::PatternId) -> bool {
        match &self.source.pattern(id).kind {
            hir::PatternKind::Binding { .. } => true,
            hir::PatternKind::Or(patterns) => {
                patterns.iter().any(|pattern| self.binds_names(*pattern))
            }
            hir::PatternKind::Path {
                fields: Some(fields),
                ..
            } => fields
                .fields
                .iter()
                .any(|field| self.binds_names(field.pattern)),
            _ => false,
        }
    }

    /// `value?`. `branch` is the call of `Try.branch(value)` that lowering made of it.
    pub(super) fn r#try(&mut self, branch: hir::ExpressionId, span: Span) -> Typed {
        let source = self.source;
        let value = match &source.expression(branch).kind {
            hir::ExpressionKind::Call { arguments, .. } => {
                arguments.first().map(|argument| argument.value)
            }
            hir::ExpressionKind::MethodCall { receiver, .. } => Some(*receiver),
            _ => None,
        };
        let Some(value) = value else {
            return self.not_yet("`?` here", span);
        };
        let (value, variable) = self.expression(value);
        if self.inference.is_error(variable) {
            return self.error_node(span);
        }
        let Some((def, arguments)) = self.inference.named(variable, self.checker.thir.types())
        else {
            return self.not_yet("`?` on a type that is not known to be an enum", span);
        };
        let Some(enumeration) = self.checker.enum_of(def) else {
            return self.not_yet("`?` on this type", span);
        };
        if enumeration
            .variants
            .iter()
            .all(|variant| variant.exit == Exit::Stays)
        {
            let r#type = self.checker.name_of(def);
            self.fault(TypeFaultKind::NotTryType { r#type }, span);
            return self.error_node(span);
        }
        let mut staying = enumeration
            .variants
            .iter()
            .enumerate()
            .filter(|(_, variant)| variant.exit == Exit::Stays);
        let (success, payload) = match (staying.next(), staying.next()) {
            (Some(found), None) => found,
            (None, _) => {
                self.fault(TypeFaultKind::NoValueVariant, span);
                return self.error_node(span);
            }
            _ => {
                self.fault(TypeFaultKind::ManyValueVariants, span);
                return self.error_node(span);
            }
        };
        let result = match &*payload.fields {
            [] => {
                let none = self.primitive(vocab::InternalType::None);
                self.inference.known(none)
            }
            [field] => self.instantiate(field.r#type, &arguments),
            _ => return self.not_yet("`?` with a payload of several fields", span),
        };

        // each exit goes to the variant of the same name of what the function returns
        let returned = self.returns.and_then(|returns| {
            let (def, arguments) = self.inference.named(returns, self.checker.thir.types())?;
            Some((self.checker.enum_of(def)?, arguments))
        });
        let mut exits = Vec::new();
        for (position, variant) in enumeration.variants.iter().enumerate() {
            if variant.exit == Exit::Stays {
                continue;
            }
            let target = returned.as_ref().and_then(|(returned, _)| {
                returned.variants.iter().enumerate().find(|(_, it)| {
                    it.exit == Exit::Passes
                        && it.name.as_str() == variant.name.as_str()
                        && it.fields.len() == variant.fields.len()
                })
            });
            let (Some((at, target)), Some((_, returned_arguments))) = (target, returned.as_ref())
            else {
                let variant = variant.name.as_str().into();
                self.fault(TypeFaultKind::QuestionMismatch { variant }, span);
                break;
            };
            let mut through = None;
            for (field, expected) in variant.fields.iter().zip(&*target.fields) {
                let found = self.instantiate(field.r#type, &arguments);
                let expected = self.instantiate(expected.r#type, returned_arguments);
                match self.conversion_of_exit(found, expected) {
                    Some(conversion) if variant.fields.len() == 1 => through = Some(conversion),
                    _ => {
                        self.coerce(found, expected, Asker::Nothing, span);
                    }
                }
            }
            exits.push(TryExit {
                name: variant.name.clone(),
                fields: variant.fields.len(),
                from: position,
                to: at,
                through,
            });
        }
        let success = TryPayload {
            variant: success,
            name: payload.name.clone(),
        };
        let kind = ExpressionKind::Try {
            value,
            success,
            exits: Arr::from_vec(exits),
        };
        self.node(kind, span, result)
    }

    /// The cast from `found` to `expected` (`From`, GRAMMAR 2.4): a written one, or the one of a `#[from]`.
    fn conversion_of_exit(&mut self, found: Variable, expected: Variable) -> Option<Conversion> {
        let found = self.inference.known_type(found)?;
        let expected = self.inference.known_type(expected)?;
        if found == expected || found == TypeId::ERROR || expected == TypeId::ERROR {
            return None;
        }
        let by = self
            .written_conversion(found, expected)
            .or_else(|| self.variant_marked_from(found, expected))?;
        Some(Conversion {
            r#type: expected,
            by,
        })
    }

    fn written_conversion(&mut self, found: TypeId, expected: TypeId) -> Option<ConversionBy> {
        let casts = self.checker.casts(expected, 1);
        let cast = casts.into_iter().find(|&cast| {
            self.checker.signature_of(cast).is_some_and(|signature| {
                signature.generics.is_empty()
                    && matches!(&*signature.parameters, [one] if one.r#type == found)
            })
        })?;
        Some(ConversionBy::Cast(cast))
    }

    fn variant_marked_from(&mut self, found: TypeId, expected: TypeId) -> Option<ConversionBy> {
        let Type::Named { def, arguments } = self.checker.thir.types().get(expected) else {
            return None;
        };
        let (def, arguments) = (*def, arguments.to_vec());
        let hir::ItemKind::Enum(declaration) = &self.checker.item_of(def)?.kind else {
            return None;
        };
        let marked: Vec<usize> = declaration
            .variants
            .iter()
            .enumerate()
            .filter(|(_, variant)| {
                matches!(&variant.shape, hir::VariantShape::Tuple(items)
                    if matches!(&**items, [one] if one.attributes.iter().any(is_from)))
            })
            .map(|(at, _)| at)
            .collect();
        let enumeration = self.checker.enum_of(def)?;
        for at in marked {
            let variant = &enumeration.variants[at];
            let [field] = &*variant.fields else {
                continue;
            };
            if self.checker.substitute(field.r#type, &arguments) == found {
                let name = variant.name.clone();
                return Some(ConversionBy::Variant { at, name });
            }
        }
        None
    }
}

fn is_from(attribute: &ast::Attribute) -> bool {
    &*attribute.name == "from"
}

/// Whether a field is one of a tuple-like variant, which is named by its position.
fn is_position(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_digit())
}
