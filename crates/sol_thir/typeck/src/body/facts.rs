//! What a fault of a body says besides its name: types as they are read, and what asked for a type.

use collect::DefId;
use faults::{Faultable, Fix};
use hir::ItemKind;
use thir::{ExpressionKind, Type, TypeId};
use utils::span::Span;
use vocab::InternalType;

use super::BodyChecker;
use crate::{
    TypeFault, TypeFaultKind,
    infer::{Shape, Variable, View},
};

/// What wants the type a value is compared with. A span is where that is written.
#[derive(Clone, Copy)]
pub(super) enum Asker<'n> {
    Parameter {
        name: &'n str,
        span: Option<Span>,
    },
    Field {
        name: &'n str,
        span: Option<Span>,
    },
    Result(Option<Span>),
    /// the type written on a declaration
    Declared(Span),
    /// the left of an assignment
    Place(Option<Span>),
    Condition,
    /// one of the values that are one, such as the branches of an `if`
    Branch,
    Discarded,
    Nothing,
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The name that the call at `span` is made by, or all of it for what is no call.
    pub(super) fn named(&self, span: Span) -> Span {
        let at = (span.path, span.start.line, span.start.offset);
        self.callee_names.get(&at).copied().unwrap_or(span)
    }

    /// What of `value` is at fault when its type is: a block is what its last expression gives.
    pub(super) fn blamed(&self, value: thir::ExpressionId, span: Span) -> Span {
        match &self.body.expression(value).kind {
            ExpressionKind::Block {
                tail: Some(tail), ..
            } => self.blamed(*tail, self.body.expression(*tail).span),
            _ => span,
        }
    }

    /// `MismatchedTypes` of a `value` where `expected` is wanted by `asker`.
    pub(super) fn mismatched(
        &mut self,
        value: Variable,
        expected: Variable,
        asker: Asker,
        span: Span,
    ) {
        let found = self.describe(value);
        let expected = self.describe(expected);
        let primary = format!("this is {found}");
        let kind = TypeFaultKind::MismatchedTypes {
            expected: expected.as_str().into(),
            found: found.into(),
        };
        let fault = TypeFault::new_error(kind, span).with_primary(primary);
        let (at, message) = match asker {
            Asker::Parameter { name, span } => {
                (span, format!("the parameter `{name}` is {expected}"))
            }
            Asker::Field { name, span } => (span, format!("the field `{name}` is {expected}")),
            Asker::Result(span) => (span, format!("the result is {expected}")),
            Asker::Declared(span) => (Some(span), format!("declared as {expected}")),
            Asker::Place(span) => (span, format!("this holds {expected}")),
            Asker::Branch => (None, format!("the other branches give {expected}")),
            Asker::Condition => (None, "a condition is a `bool`".to_owned()),
            Asker::Discarded => (
                None,
                "nothing takes this value, so it has to be `none`".to_owned(),
            ),
            Asker::Nothing => {
                self.checker.faults.push(fault);
                return;
            }
        };
        let fault = match at {
            Some(at) => fault.with_label(at, message),
            None => fault.with_note(message),
        };
        self.checker.faults.push(fault);
    }

    /// Offers an empty impl of `r#trait` beside the declaration of `r#type`, when this crate declares it.
    pub(super) fn offer_impl(&self, fault: TypeFault, r#type: TypeId, r#trait: DefId) -> TypeFault {
        let Type::Named { def, .. } = self.checker.thir.types().get(r#type) else {
            return fault;
        };
        if def.krate() != self.checker.thir.krate() {
            return fault;
        }
        let Some(declared) = self.checker.item_of(*def) else {
            return fault;
        };
        if !matches!(declared.kind, ItemKind::Struct(_) | ItemKind::Enum(_)) {
            return fault;
        }
        let (on, implemented) = (self.checker.name_of(*def), self.checker.name_of(r#trait));
        let message = format!("implement `{implemented}` for `{on}`");
        let text = format!("\n{on}::impl {implemented} {{}}");
        fault.with_fix(Fix::after(declared.span, text, message))
    }

    /// Offers the name `meant` for what is at `span`, on the fault that was last reported.
    pub(super) fn offer_name(&mut self, meant: Option<&str>, span: Span) {
        let Some(meant) = meant else {
            return;
        };
        if let Some(fault) = self.checker.faults.pop() {
            let message = format!("did you mean `{meant}`?");
            let fix = Fix::suggested(span, meant, message);
            self.checker.faults.push(fault.with_fix(fix));
        }
    }

    /// Offers to lend `value` when a reference to what it is was wanted: the fault of `value` is the last one.
    pub(super) fn offer_borrow(&mut self, value: thir::ExpressionId, span: Span) {
        // a `&` before anything else could take a part of it only
        let kind = &self.body.expression(value).kind;
        if !matches!(
            kind,
            ExpressionKind::Local(_) | ExpressionKind::Field { .. }
        ) {
            return;
        }
        let Some(fault) = self.checker.faults.pop() else {
            return;
        };
        let borrow = match &fault.kind {
            TypeFaultKind::MismatchedTypes { expected, found } => {
                ["&", "&mut "].into_iter().find(|borrow| {
                    let wanted = expected
                        .strip_prefix('`')
                        .and_then(|it| it.strip_prefix(borrow));
                    let Some(wanted) = wanted.and_then(|it| it.strip_suffix('`')) else {
                        return false;
                    };
                    // a number that has no type yet takes that of what is wanted
                    match &**found {
                        "an integer" => wanted
                            .parse::<InternalType>()
                            .is_ok_and(|_| wanted.starts_with('i') || wanted.starts_with('u')),
                        "a float" => matches!(wanted, "f32" | "f64"),
                        _ => *found == format!("`{wanted}`").into(),
                    }
                })
            }
            _ => None,
        };
        let fault = match borrow {
            Some(borrow) => fault.with_fix(Fix::before(span, borrow, "lend it instead")),
            None => fault,
        };
        self.checker.faults.push(fault);
    }

    /// `` `[dyn]int` ``, or "an integer" for a number that has no type yet. A part nothing decided is `_`.
    pub(super) fn describe(&mut self, variable: Variable) -> String {
        match self.inference.view(variable) {
            View::Integer => "an integer".to_owned(),
            View::Float => "a float".to_owned(),
            View::Unknown => "a value of an unknown type".to_owned(),
            _ => format!("`{}`", self.spelled(variable)),
        }
    }

    pub(super) fn type_name(&self, r#type: TypeId) -> String {
        self.checker.type_name(r#type)
    }

    /// The type of `variable` in sol syntax.
    fn spelled(&mut self, variable: Variable) -> String {
        let (shape, parts) = match self.inference.view(variable) {
            View::Known(r#type) => return self.type_name(r#type),
            View::Integer => return "int".to_owned(),
            View::Float => return "f64".to_owned(),
            View::Unknown => return "_".to_owned(),
            View::Holds(shape, parts) => (shape.clone(), parts.to_vec()),
        };
        let parts: Vec<String> = parts.into_iter().map(|part| self.spelled(part)).collect();
        match shape {
            Shape::Reference(mutable) if mutable.is_mut() => format!("&mut {}", parts.concat()),
            Shape::Reference(_) => format!("&{}", parts.concat()),
            Shape::Pointer => format!("*{}", parts.concat()),
            Shape::Tuple => format!("({})", parts.join(", ")),
            // what is left holds its parts in ways of its own: the type is written with what is decided
            shape => {
                let types = vec![TypeId::ERROR; parts.len()];
                let r#type = self.checker.thir.intern(shape.holding(types));
                let written = self.type_name(r#type);
                let mut parts = parts.iter();
                written
                    .split("<error>")
                    .enumerate()
                    .map(|(at, text)| match at {
                        0 => text.to_owned(),
                        _ => format!("{}{text}", parts.next().map_or("_", String::as_str)),
                    })
                    .collect()
            }
        }
    }

    /// Where the parameter at `position` of `function` has its type written.
    pub(super) fn parameter_span(&self, function: Option<DefId>, position: usize) -> Option<Span> {
        match &self.checker.item_of(function?)?.kind {
            ItemKind::Function(function) => Some(function.parameters.get(position)?.r#type.span),
            _ => None,
        }
    }

    /// Where `function` asks `r#trait` of its type parameter at `position`.
    pub(super) fn bound_span(
        &self,
        function: DefId,
        position: usize,
        r#trait: DefId,
    ) -> Option<Span> {
        let ItemKind::Function(function) = &self.checker.item_of(function)?.kind else {
            return None;
        };
        let parameter = function.generics.parameters.get(position)?;
        let written = parameter.bounds.iter().find(|written| {
            self.checker.trait_of(written).map(|(found, _)| found) == Some(r#trait)
        })?;
        Some(written.span)
    }

    pub(super) fn field_span(&self, r#struct: DefId, position: usize) -> Option<Span> {
        match &self.checker.item_of(r#struct)?.kind {
            ItemKind::Struct(declaration) => Some(declaration.fields.get(position)?.r#type.span),
            _ => None,
        }
    }

    /// Where the return type of the body that is checked is written, when it is.
    pub(super) fn result_asker(&self) -> Asker<'static> {
        let span = match self.checker.item_of(self.def).map(|item| &item.kind) {
            // a type that is not written has the span of the name
            Some(ItemKind::Function(function))
                if function.return_type.span != function.name.span =>
            {
                Some(function.return_type.span)
            }
            _ => None,
        };
        Asker::Result(span)
    }

    /// The local `place` is a part of: its name and where it is declared.
    pub(super) fn local_of(&self, place: thir::ExpressionId) -> Option<(Box<str>, Span)> {
        match &self.body.expression(place).kind {
            ExpressionKind::Local(local) => {
                let (&source, _) = self.locals.iter().find(|(_, (it, _))| it == local)?;
                let local = self.source.local(source);
                Some((local.name.as_str().into(), local.span))
            }
            ExpressionKind::Field { target, .. } => self.local_of(*target),
            _ => None,
        }
    }

    /// `AssignToImmutable` of `place`, which is what is marked.
    pub(super) fn immutable(&mut self, place: thir::ExpressionId) {
        let span = self.body.expression(place).span;
        if self.is_captured(place) {
            self.unsupported("changing a captured variable", span);
            return;
        }
        let local = self.local_of(place);
        let name = local.as_ref().map(|(name, _)| name.clone());
        let kind = TypeFaultKind::AssignToImmutable { name };
        let mut fault = TypeFault::new_error(kind, span);
        if let Some((name, declared)) = local {
            let message = format!("declare `{name}` as `mut`");
            fault = fault
                .with_label(declared, "declared here without `mut`")
                .with_fix(Fix::before(declared, "mut ", message));
        }
        self.checker.faults.push(fault);
    }

    /// Whether `place` is a captured variable or a part of one.
    fn is_captured(&self, place: thir::ExpressionId) -> bool {
        self.captured_places.contains(&place)
            || match self.body.expression(place).kind {
                ExpressionKind::Field { target, .. } => self.is_captured(target),
                ExpressionKind::Dereference(operand) => self.is_captured(operand),
                _ => false,
            }
    }
}
