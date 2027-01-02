//! Variant chains (GRAMMAR 5.8): `value.Variant{..}.Other{..}.else{..}`. A chain is typed into the `match` it
//! stands for, so nothing after typeck knows of it.

use collect::DefId;
use faults::{Faultable, Fix};
use thir::{Arm, ExpressionKind, PatternKind, Type, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::Span,
};
use vocab::{Ident, InternalType};

use super::{Asker, BodyChecker, Typed, pattern::Tested};
use crate::{TypeFault, TypeFaultKind, TypeFaultTag, infer::Variable};

/// One `.Variant{..}` of a chain.
struct Link<'a> {
    name: &'a Ident,
    binding: hir::LocalId,
    body: hir::ExpressionId,
    shorthand: Option<hir::Shorthand>,
}

struct Chain<'a> {
    scrutinee: hir::ExpressionId,
    /// in the order they are written
    links: Vec<Link<'a>>,
    otherwise: Option<hir::ExpressionId>,
}

/// What a chain gives.
enum Outcome {
    /// no variant is left, so the blocks decide, as in a `match`
    Joined(Option<Variable>),
    /// what is left decides, and every block has to give it
    Fixed(Variable),
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The chain that ends in `last`.
    pub(super) fn variant_chain(&mut self, last: hir::ExpressionId, span: Span) -> Typed {
        let chain = self.chain_of(last);
        let (scrutinee, variable) = self.expression(chain.scrutinee);
        let tested = self.tested(variable);
        if self.inference.is_error(tested.variable) {
            self.skip_chain(&chain);
            return self.error_node(span);
        }
        let types = self.checker.thir.types();
        let found = self
            .inference
            .named(tested.variable, types)
            .and_then(|(def, arguments)| Some((self.checker.enum_of(def)?, def, arguments)));
        let Some((enumeration, def, arguments)) = found else {
            self.not_an_enum(&chain, &tested, span);
            self.skip_chain(&chain);
            return self.error_node(span);
        };

        // the variants the chain names, each with its block
        let mut named: Vec<(usize, &Link)> = Vec::new();
        for link in &chain.links {
            let position = enumeration
                .variants
                .iter()
                .position(|variant| variant.name.str == link.name.str);
            let fault = match position {
                None => TypeFaultKind::UnknownChainVariant {
                    name: link.name.as_str().into(),
                    on: self.checker.name_of(def),
                },
                Some(position) if named.iter().any(|(it, _)| *it == position) => {
                    TypeFaultKind::DuplicateChainVariant {
                        name: link.name.as_str().into(),
                    }
                }
                Some(position) => {
                    named.push((position, link));
                    continue;
                }
            };
            self.fault(fault, link.name.span);
            self.skip_block(link.binding, link.body);
        }
        let remaining: Vec<usize> = match chain.otherwise {
            Some(_) => Vec::new(),
            None => (0..enumeration.variants.len())
                .filter(|position| !named.iter().any(|(it, _)| it == position))
                .collect(),
        };

        let mut outcome = match *remaining.as_slice() {
            [] => Outcome::Joined(None),
            [left] => {
                let fields = &enumeration.variants[left].fields;
                match &**fields {
                    [] => Outcome::Fixed(self.known_primitive(InternalType::None)),
                    [field] => {
                        let variable = self.instantiate(field.r#type, &arguments);
                        let payload = Tested {
                            variable,
                            reference: tested.reference,
                        };
                        Outcome::Fixed(self.bound(&payload))
                    }
                    _ => {
                        self.unsupported("a chain that leaves a variant with several fields", span);
                        self.skip_chain(&chain);
                        return self.error_node(span);
                    }
                }
            }
            // the value goes on unchanged
            _ => Outcome::Fixed(self.bound(&tested)),
        };

        let mut arms = Vec::new();
        for (position, link) in named {
            let variant = &enumeration.variants[position];
            let payload = match &*variant.fields {
                [field] => Some(self.instantiate(field.r#type, &arguments)),
                _ => None,
            };
            let bound = payload.map(|variable| {
                let payload = Tested {
                    variable,
                    reference: tested.reference,
                };
                self.bound(&payload)
            });
            let variable = bound.unwrap_or_else(|| self.inference.known(TypeId::ERROR));
            let local = self.declare(link.binding, variable);
            let body = self.block_value(link, variant.fields.is_empty());
            let reported = self.checker.faults.len();
            let body = self.given(body, &mut outcome);
            if chain.links.len() == 1 && chain.otherwise.is_none() && self.mapped_by(def, link) {
                self.report_map_form(link, reported);
            }
            let mut fields = Vec::new();
            if self.read_locals.contains(&link.binding) {
                match payload {
                    Some(variable) => {
                        let binding = PatternKind::Binding { local, sub: None };
                        fields.push((0, self.made_pattern(binding, variable, link.name.span)));
                    }
                    None => self.unsupported(
                        "the payload of a variant that does not have one field",
                        link.name.span,
                    ),
                }
            }
            let kind = PatternKind::Variant {
                variant: position,
                name: variant.name.clone(),
                fields: Arr::from_vec(fields),
            };
            let pattern = self.made_pattern(kind, tested.variable, link.name.span);
            arms.push(Arm {
                pattern,
                guard: None,
                body,
            });
        }
        if let Some(otherwise) = chain.otherwise {
            let body = self.expression(otherwise);
            let body = self.given(body, &mut outcome);
            let span = self.body.expression(body).span;
            let pattern = self.made_pattern(PatternKind::Wild, tested.variable, span);
            arms.push(Arm {
                pattern,
                guard: None,
                body,
            });
        }
        let result = match outcome {
            Outcome::Fixed(result) => result,
            Outcome::Joined(Some(result)) => result,
            Outcome::Joined(None) => self.known_primitive(InternalType::Never),
        };
        match *remaining.as_slice() {
            [] => {}
            [left] => {
                let variant = &enumeration.variants[left];
                let mut fields = Vec::new();
                let body = match &*variant.fields {
                    [field] => {
                        let payload = self.instantiate(field.r#type, &arguments);
                        let (pattern, body) = self.passed_on(payload, result, span);
                        fields.push((0, pattern));
                        body
                    }
                    _ => {
                        let none = self.primitive(InternalType::None);
                        self.typed(ExpressionKind::Unit, span, none).0
                    }
                };
                let kind = PatternKind::Variant {
                    variant: left,
                    name: variant.name.clone(),
                    fields: Arr::from_vec(fields),
                };
                let pattern = self.made_pattern(kind, tested.variable, span);
                arms.push(Arm {
                    pattern,
                    guard: None,
                    body,
                });
            }
            _ => {
                let (pattern, body) = self.passed_on(tested.variable, result, span);
                arms.push(Arm {
                    pattern,
                    guard: None,
                    body,
                });
            }
        }
        let kind = ExpressionKind::Match {
            scrutinee,
            arms: Arr::from_vec(arms),
        };
        self.node(kind, span, result)
    }

    /// `value->Variant{..}`: the payload of one variant is what the block gives, and every other value stays
    /// as it is.
    pub(super) fn variant_map(&mut self, id: hir::ExpressionId, span: Span) -> Typed {
        let chain = self.chain_of(id);
        let (scrutinee, variable) = self.expression(chain.scrutinee);
        let tested = self.tested(variable);
        let Some(link) = chain.links.first() else {
            return self.error_node(span);
        };
        if self.inference.is_error(tested.variable) {
            self.skip_chain(&chain);
            return self.error_node(span);
        }
        let types = self.checker.thir.types();
        let found = self
            .inference
            .named(tested.variable, types)
            .and_then(|(def, arguments)| Some((self.checker.enum_of(def)?, def, arguments)));
        let Some((enumeration, def, arguments)) = found else {
            self.not_an_enum(&chain, &tested, span);
            self.skip_chain(&chain);
            return self.error_node(span);
        };
        let Some(mapped) = enumeration
            .variants
            .iter()
            .position(|variant| variant.name.str == link.name.str)
        else {
            let fault = TypeFaultKind::UnknownChainVariant {
                name: link.name.as_str().into(),
                on: self.checker.name_of(def),
            };
            self.fault(fault, link.name.span);
            self.skip_chain(&chain);
            return self.error_node(span);
        };
        let fields = &enumeration.variants[mapped].fields;
        if fields.len() > 1 {
            self.unsupported("mapping a variant with several fields", span);
            self.skip_chain(&chain);
            return self.error_node(span);
        }
        let others_hold_something = enumeration
            .variants
            .iter()
            .enumerate()
            .any(|(position, variant)| position != mapped && !variant.fields.is_empty());
        // what is passed on has to be owned, and behind a reference it is not
        if tested.reference.is_some() && others_hold_something {
            self.unsupported("`->` through a reference", span);
            self.skip_chain(&chain);
            return self.error_node(span);
        }

        // the type argument that is the mapped payload, and nowhere else, may change
        let mut given = arguments.clone();
        if let [field] = &**fields
            && let Some(index) = self.parameter_of(field.r#type)
            && self.only_in(&enumeration, mapped, index)
            && let Some(argument) = given.get_mut(index)
        {
            *argument = self.type_variables(1)[0];
        }
        let result = self.enum_type(def, given.clone());

        let mut arms = Vec::new();
        for (position, variant) in enumeration.variants.iter().enumerate() {
            let mut patterns = Vec::new();
            let mut values = Vec::new();
            if position == mapped {
                let payload = variant
                    .fields
                    .first()
                    .map(|field| self.instantiate(field.r#type, &arguments));
                let bound = payload.map(|variable| {
                    let payload = Tested {
                        variable,
                        reference: tested.reference,
                    };
                    self.bound(&payload)
                });
                let variable = bound.unwrap_or_else(|| self.inference.known(TypeId::ERROR));
                let local = self.declare(link.binding, variable);
                let (body, variable) = self.block_value(link, payload.is_none());
                if self.read_locals.contains(&link.binding) {
                    match payload {
                        Some(payload) => {
                            let binding = PatternKind::Binding { local, sub: None };
                            let pattern = self.made_pattern(binding, payload, link.name.span);
                            patterns.push((0, pattern));
                        }
                        None => self.unsupported(
                            "the payload of a variant that does not have one field",
                            link.name.span,
                        ),
                    }
                }
                let value_span = self.body.expression(body).span;
                match variant.fields.first() {
                    Some(field) => {
                        let expected = self.instantiate(field.r#type, &given);
                        let value =
                            self.coerce_value(body, variable, expected, Asker::Nothing, value_span);
                        values.push((field.name.clone(), value));
                    }
                    // nothing to replace: the block runs, and has to give nothing
                    None => {
                        let none = self.known_primitive(InternalType::None);
                        self.coerce(variable, none, Asker::Nothing, value_span);
                        values.push((link.name.clone(), body));
                    }
                }
            } else {
                for (index, field) in variant.fields.iter().enumerate() {
                    let payload = self.instantiate(field.r#type, &arguments);
                    let (pattern, value) = self.passed_on(payload, payload, span);
                    patterns.push((index, pattern));
                    values.push((field.name.clone(), value));
                }
            }
            let kind = PatternKind::Variant {
                variant: position,
                name: variant.name.clone(),
                fields: Arr::from_vec(patterns),
            };
            let pattern = self.made_pattern(kind, tested.variable, link.name.span);
            let body = self.rebuilt(position, variant, values, result, span);
            arms.push(Arm {
                pattern,
                guard: None,
                body,
            });
        }
        let kind = ExpressionKind::Match {
            scrutinee,
            arms: Arr::from_vec(arms),
        };
        self.node(kind, span, result)
    }

    /// The variant at `position` made of `values`. A value for a variant without fields is only run.
    fn rebuilt(
        &mut self,
        position: usize,
        variant: &thir::Variant,
        values: Vec<(Ident, thir::ExpressionId)>,
        result: Variable,
        span: Span,
    ) -> thir::ExpressionId {
        let mut fields = Vec::new();
        let mut run = Vec::new();
        for (index, (name, value)) in values.into_iter().enumerate() {
            if variant.fields.is_empty() {
                run.push(thir::Statement::Expression(value));
            } else {
                fields.push(thir::Argument { index, name, value });
            }
        }
        let kind = ExpressionKind::Variant {
            variant: position,
            name: variant.name.clone(),
            fields: Arr::from_vec(fields),
        };
        let made = self.node(kind, span, result).0;
        if run.is_empty() {
            return made;
        }
        let kind = ExpressionKind::Block {
            statements: Arr::from_vec(run),
            tail: Some(made),
        };
        self.node(kind, span, result).0
    }

    /// The index of the type parameter that `type` is.
    fn parameter_of(&self, r#type: TypeId) -> Option<usize> {
        match self.checker.thir.types().get(r#type) {
            Type::Parameter { index, .. } => Some(*index as usize),
            _ => None,
        }
    }

    /// Whether no variant but `mapped` has the type parameter `index` in its fields.
    fn only_in(&self, enumeration: &thir::Enum, mapped: usize, index: usize) -> bool {
        enumeration
            .variants
            .iter()
            .enumerate()
            .filter(|(position, _)| *position != mapped)
            .flat_map(|(_, variant)| variant.fields.iter())
            .all(|field| match self.parameter_of(field.r#type) {
                Some(other) => other != index,
                // a parameter inside another type may be this one
                None => !self.checker.thir.types().has_parameter(field.r#type),
            })
    }

    fn chain_of(&self, last: hir::ExpressionId) -> Chain<'a> {
        let source = self.source;
        let mut links = Vec::new();
        let mut otherwise = None;
        let mut at = last;
        let scrutinee = loop {
            let (value, continues) = match &source.expression(at).kind {
                hir::ExpressionKind::VariantAccess {
                    value,
                    name,
                    binding,
                    body,
                    shorthand,
                    continues,
                    ..
                } => {
                    links.push(Link {
                        name,
                        binding: *binding,
                        body: *body,
                        shorthand: *shorthand,
                    });
                    (*value, *continues)
                }
                hir::ExpressionKind::VariantElse {
                    value,
                    body,
                    continues,
                } => {
                    otherwise = Some(*body);
                    (*value, *continues)
                }
                _ => break at,
            };
            if !continues {
                break value;
            }
            at = value;
        };
        links.reverse();
        Chain {
            scrutinee,
            links,
            otherwise,
        }
    }

    fn not_an_enum(&mut self, chain: &Chain<'a>, tested: &Tested, span: Span) {
        match (
            self.inference.known_type(tested.variable),
            chain.links.first(),
        ) {
            (Some(r#type), Some(link)) => {
                let fault = TypeFaultKind::UnknownChainVariant {
                    name: link.name.as_str().into(),
                    on: self.type_name(r#type).into(),
                };
                self.fault(fault, link.name.span);
            }
            _ => self.unsupported(
                "a variant block on a value whose type is not known here",
                span,
            ),
        }
    }

    /// Types the blocks of a chain that cannot be typed, for the faults inside them.
    fn skip_chain(&mut self, chain: &Chain<'a>) {
        for link in &chain.links {
            self.skip_block(link.binding, link.body);
        }
        if let Some(otherwise) = chain.otherwise {
            self.expression(otherwise);
        }
    }

    fn skip_block(&mut self, binding: hir::LocalId, body: hir::ExpressionId) {
        let variable = self.inference.known(TypeId::ERROR);
        self.declare(binding, variable);
        self.expression(body);
    }

    /// Whether `link` alone on a value of the enum `def` is what a map would be written as.
    fn mapped_by(&self, def: DefId, link: &Link<'a>) -> bool {
        let language = &self.checker.language;
        match link.name.as_str() {
            "Some" => language.option == Some(def),
            "Ok" => language.result == Some(def),
            _ => false,
        }
    }

    /// A block of such a link that does not fit what the chain gives was meant as a map (GRAMMAR 5.8).
    fn report_map_form(&mut self, link: &Link<'a>, reported: usize) {
        for fault in &mut self.checker.faults[reported..] {
            if fault.kind().tag() != TypeFaultTag::MismatchedTypes {
                continue;
            }
            let span = *fault.span();
            let name = link.name.as_str().into();
            // the `.` that the name follows
            let mut dot = link.name.span;
            dot.end = dot.start;
            dot.start.offset = dot.start.offset.saturating_sub(1);
            let fix = Fix::suggested(dot, "->", "map the value instead");
            *fault = TypeFault::new_error(TypeFaultKind::UseMapForm { name }, span).with_fix(fix);
        }
    }

    /// The block of `link`, or the call of the function that it only names.
    fn block_value(&mut self, link: &Link<'a>, without_payload: bool) -> Typed {
        let Some(shorthand) = link.shorthand else {
            return self.expression(link.body);
        };
        let call = if without_payload {
            shorthand.alone
        } else {
            shorthand.applied
        };
        if !self.names_function(call) {
            return self.expression(link.body);
        }
        let reported = self.checker.faults.len();
        let typed = self.expression(call);
        for fault in &mut self.checker.faults[reported..] {
            if matches!(
                fault.kind().tag(),
                TypeFaultTag::MissingArgument | TypeFaultTag::UnexpectedArgument
            ) {
                let span = self.source.expression(call).span;
                *fault = TypeFault::new_error(TypeFaultKind::WrongShorthandArity, span);
            }
        }
        typed
    }

    /// Whether the callee of `call` is a function, rather than a constant or a variant. A name after a type
    /// is one when it is written as a function is, in `camelCase`.
    fn names_function(&self, call: hir::ExpressionId) -> bool {
        let source = self.source;
        let hir::ExpressionKind::Call { callee, .. } = &source.expression(call).kind else {
            return false;
        };
        let hir::ExpressionKind::Path(path) = &source.expression(*callee).kind else {
            return false;
        };
        if self.checker.variant_named(path).is_some() {
            return false;
        }
        match (path.resolution, &*path.tail) {
            (hir::Resolution::Nested(_), []) => true,
            (hir::Resolution::Definition(def), []) => self.checker.is_function(def),
            (_, [name]) => name.name.as_str().starts_with(char::is_lowercase),
            _ => false,
        }
    }

    /// The value of a block, as part of what the chain gives.
    fn given(&mut self, (body, variable): Typed, outcome: &mut Outcome) -> thir::ExpressionId {
        let span = self.body.expression(body).span;
        match outcome {
            Outcome::Joined(result) => {
                *result = Some(match *result {
                    Some(result) => self.join(result, variable, span),
                    None => variable,
                });
                body
            }
            Outcome::Fixed(expected) => {
                self.coerce_value(body, variable, *expected, Asker::Branch, span)
            }
        }
    }

    /// The pattern and body of an arm that gives the value of the type `tested` as it is.
    fn passed_on(
        &mut self,
        tested: Variable,
        result: Variable,
        span: Span,
    ) -> (thir::PatternId, thir::ExpressionId) {
        let name = Ident::new(&mut SharedStrFactory::default(), "rest", span);
        let local = self.body.alloc_local(thir::Local {
            name,
            mutable: ast::Mutable::Immut,
            r#type: TypeId::ERROR,
            span: Span::new_error(),
            constant: false,
        });
        self.unrolled.push((local, result));
        let binding = PatternKind::Binding { local, sub: None };
        let pattern = self.made_pattern(binding, tested, span);
        let body = self.node(ExpressionKind::Local(local), span, result).0;
        (pattern, body)
    }

    pub(super) fn made_pattern(
        &mut self,
        kind: PatternKind,
        tested: Variable,
        span: Span,
    ) -> thir::PatternId {
        let pattern = self.body.alloc_pattern(thir::Pattern {
            kind,
            r#type: TypeId::ERROR,
            span,
        });
        self.pattern_types.push((pattern, tested));
        pattern
    }
}
