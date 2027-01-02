//! Tuples (GRAMMAR 5.7): their literals, the fields called by position, the patterns that take them apart and
//! the declarations that do, which are written as one declaration for each name.

use ast::Mutable;
use thir::{ExpressionKind, Local, PatternKind, Statement, Type, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::Span,
};
use vocab::Ident;

use super::{Asker, BodyChecker, Typed, pattern::Tested};
use crate::{
    TypeFaultKind,
    infer::{Class, Shape, Variable, View},
};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    pub(super) fn tuple(&mut self, items: &[hir::ExpressionId], span: Span) -> Typed {
        let mut values = Vec::with_capacity(items.len());
        let mut parts = Vec::with_capacity(items.len());
        for &item in items {
            let (value, variable) = self.expression(item);
            values.push(value);
            parts.push(variable);
        }
        let tuple = self.inference.structure(Shape::Tuple, parts);
        self.node(ExpressionKind::Tuple(Arr::from_vec(values)), span, tuple)
    }

    /// The field `name` of `target`, a tuple of the type `tuple`.
    pub(super) fn tuple_field(
        &mut self,
        target: thir::ExpressionId,
        tuple: TypeId,
        parts: &[TypeId],
        name: &Ident,
        span: Span,
    ) -> Typed {
        let position = name.as_str().parse::<usize>().ok();
        let Some((index, &part)) = position.and_then(|it| Some((it, parts.get(it)?))) else {
            let on = self.type_name(tuple).into();
            let kind = TypeFaultKind::UnknownItem {
                name: name.as_str().into(),
                on,
            };
            self.fault(kind, name.span);
            return self.error_node(span);
        };
        let kind = ExpressionKind::Field {
            target,
            index,
            name: name.clone(),
        };
        let part = self.inference.known(part);
        self.node(kind, span, part)
    }

    /// What each of the `count` parts of the tuple `variable` holds. A value that is no such tuple is a fault.
    fn parts_of_tuple(
        &mut self,
        variable: Variable,
        count: usize,
        span: Span,
    ) -> Option<Vec<Variable>> {
        match self.inference.view(variable) {
            View::Holds(Shape::Tuple, parts) if parts.len() == count => {
                return Some(parts.to_vec());
            }
            View::Known(r#type) => {
                if let Type::Tuple(parts) = self.checker.thir.types().get(r#type)
                    && parts.len() == count
                {
                    let parts = parts.clone();
                    return Some(parts.iter().map(|&it| self.inference.known(it)).collect());
                }
            }
            _ => (),
        }
        let parts: Vec<_> = (0..count)
            .map(|_| self.inference.unknown(Class::Any))
            .collect();
        let wanted = self.inference.structure(Shape::Tuple, parts.clone());
        self.coerce(variable, wanted, Asker::Nothing, span)
            .then_some(parts)
    }

    /// `(a, (b, _)) := value`: the value is kept in a local of its own, unless it is in one already, and each
    /// name takes its field of it.
    pub(super) fn take_apart_tuple(
        &mut self,
        patterns: &[hir::PatternId],
        (value, variable): Typed,
        span: Span,
        into: &mut Vec<Statement>,
    ) {
        let Some(parts) = self.parts_of_tuple(variable, patterns.len(), span) else {
            return;
        };
        let local = match self.body.expression(value).kind {
            ExpressionKind::Local(local) => local,
            _ => {
                let span = self.body.expression(value).span;
                let local = self.body.alloc_local(Local {
                    name: Ident::new(&mut SharedStrFactory::default(), "tuple", span),
                    mutable: Mutable::Immut,
                    r#type: TypeId::ERROR,
                    span: Span::new_error(),
                    constant: false,
                });
                self.unrolled.push((local, variable));
                into.push(Statement::Let {
                    local: Some(local),
                    initializer: value,
                });
                local
            }
        };
        for (index, (&pattern, part)) in patterns.iter().zip(parts).enumerate() {
            let pattern = self.source.pattern(pattern);
            let span = pattern.span;
            if matches!(pattern.kind, hir::PatternKind::Wild) {
                continue;
            }
            let (target, _) = self.node(ExpressionKind::Local(local), span, variable);
            let name = Ident::new(&mut SharedStrFactory::default(), &index.to_string(), span);
            let kind = ExpressionKind::Field {
                target,
                index,
                name,
            };
            let field = self.node(kind, span, part);
            match &pattern.kind {
                hir::PatternKind::Binding {
                    local, sub: None, ..
                } => {
                    let local = Some(self.declare(*local, part));
                    into.push(Statement::Let {
                        local,
                        initializer: field.0,
                    });
                }
                hir::PatternKind::Tuple(inner) => {
                    self.take_apart_tuple(inner, field, span, into);
                }
                _ => self.unsupported("this pattern", span),
            }
        }
    }

    pub(super) fn tuple_pattern(
        &mut self,
        patterns: &[hir::PatternId],
        tested: &Tested,
        span: Span,
    ) -> PatternKind {
        let Some(parts) = self.parts_of_tuple(tested.variable, patterns.len(), span) else {
            return PatternKind::Error;
        };
        let inside = patterns.iter().zip(parts).map(|(&pattern, variable)| {
            let inside = Tested {
                variable,
                reference: tested.reference,
            };
            self.pattern(pattern, &inside)
        });
        PatternKind::Tuple(Arr::from_vec(inside.collect()))
    }
}
