//! Variant chains (GRAMMAR 5.8): `value.Variant{..}.Other{..}.else{..}`. A chain is typed into the `match` it
//! stands for, so nothing after typeck knows of it.

use faults::Faultable;
use thir::{Arm, ExpressionKind, PatternKind, TypeId};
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
            let body = self.given(body, &mut outcome);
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
        });
        self.unrolled.push((local, result));
        let binding = PatternKind::Binding { local, sub: None };
        let pattern = self.made_pattern(binding, tested, span);
        let body = self.node(ExpressionKind::Local(local), span, result).0;
        (pattern, body)
    }

    fn made_pattern(&mut self, kind: PatternKind, tested: Variable, span: Span) -> thir::PatternId {
        let pattern = self.body.alloc_pattern(thir::Pattern {
            kind,
            r#type: TypeId::ERROR,
            span,
        });
        self.pattern_types.push((pattern, tested));
        pattern
    }
}
