use std::collections::HashMap;

use ast::{AssignOperator, FunctionKind, Generic, StatementKind as Syntax};
use hir::{Block, BodyId, ExpressionId, ExpressionKind, Statement, StatementKind};
use utils::{collections::array::Arr, span::Span};

use crate::{LowerFaultKind, function::Lowerer};

impl Lowerer<'_, '_> {
    /// A body as a block of its own scope.
    pub(crate) fn body_block(&mut self, id: ast::BodyId) -> ExpressionId {
        self.scoped(|lowerer| lowerer.block_of(id, None))
    }

    /// The statements of a body, then its value: the last expression when it has no `;`.
    pub(crate) fn block_of(
        &mut self,
        id: ast::BodyId,
        label: Option<hir::LabelId>,
    ) -> ExpressionId {
        let krate = self.cx.krate;
        let Ok(body) = krate.bodies().get(id) else {
            self.cx.fault(
                LowerFaultKind::Internal("a body id that is not in the arena".into()),
                Span::new_error(),
            );
            return self.emit(ExpressionKind::Error, Span::new_error());
        };

        let mut ids: &[ast::StatementId] = &body.statements;
        let mut tail = None;
        if let Some((last, rest)) = ids.split_last()
            && let Ok(statement) = krate.statements().get(*last)
            && let Syntax::Expression {
                value,
                ends_semicolon: false,
            } = &statement.kind
        {
            tail = Some(*value);
            ids = rest;
        }

        let hoisted = self.hoist(&body.statements);
        let statements: Vec<_> = ids
            .iter()
            .filter_map(|statement| self.statement(*statement, &hoisted))
            .collect();
        let tail = tail.map(|value| self.expression(value));

        self.emit(
            ExpressionKind::Block(Block {
                label,
                statements: Arr::from_vec(statements),
                tail,
            }),
            body.span,
        )
    }

    /// Declares the functions of a block before its statements are lowered, so all of it can call them
    /// (GRAMMAR 4.5).
    fn hoist(&mut self, statements: &[ast::StatementId]) -> HashMap<ast::StatementId, BodyId> {
        let krate = self.cx.krate;
        let mut hoisted = HashMap::new();
        for id in statements {
            let Ok(statement) = krate.statements().get(*id) else {
                continue;
            };
            let Syntax::Function(function) = &statement.kind else {
                continue;
            };
            let Ok(function) = krate.functions().get(*function) else {
                continue;
            };

            let signature = &function.signature;
            let generic = signature
                .generics
                .iter()
                .any(|generic| matches!(generic, Generic::Type(_)));

            if !matches!(signature.kind, FunctionKind::Normal) || generic {
                continue;
            }

            let body = self.next_body_id();
            let name = &signature.name;
            self.bind_function(name.as_str(), body, name.span);
            hoisted.insert(*id, body);
        }
        hoisted
    }

    fn statement(
        &mut self,
        id: ast::StatementId,
        hoisted: &HashMap<ast::StatementId, BodyId>,
    ) -> Option<Statement> {
        let krate = self.cx.krate;
        let statement = krate.statements().get(id).ok()?;
        let span = statement.span;

        let kind = match &statement.kind {
            Syntax::Import => return None,
            Syntax::Expression { value, .. } => StatementKind::Expression(self.expression(*value)),
            Syntax::Declare(declare) => {
                // the value is read before the names it declares exist: `x := x + 1` reads the old `x`
                let initializer = self.expression(declare.right);
                let r#type = declare
                    .pattern
                    .ty
                    .as_ref()
                    .map(|ty| self.lower_type(ty, span));
                let pattern = self.declare_pattern(&declare.pattern, span);
                StatementKind::Let {
                    pattern,
                    r#type,
                    initializer,
                }
            }
            Syntax::Assign {
                left,
                operator,
                right,
            } => {
                let left = self.expression(*left);
                let right = self.expression(*right);
                let kind = match operator.binary_operator() {
                    None => {
                        debug_assert_eq!(*operator, AssignOperator::Assign);
                        ExpressionKind::Assign { left, right }
                    }
                    Some(operator) => ExpressionKind::AssignOperator {
                        operator,
                        left,
                        right,
                    },
                };
                StatementKind::Expression(self.emit(kind, span))
            }
            Syntax::Return { value } => {
                let value = value.map(|value| self.expression(value));
                StatementKind::Expression(self.emit(ExpressionKind::Return(value), span))
            }
            Syntax::Function(function) if hoisted.contains_key(&id) => {
                let function = krate.functions().get(*function).ok()?;
                let body = hoisted[&id];
                self.lower_nested(body, &function.signature, function.body);
                StatementKind::Function(body)
            }
            Syntax::Function(_)
            | Syntax::Struct(_)
            | Syntax::Union(_)
            | Syntax::Enum(_)
            | Syntax::Trait(_)
            | Syntax::TypeAlias(_)
            | Syntax::Impl(_) => {
                self.cx.fault(
                    LowerFaultKind::NotYetLowered {
                        what: "an item declared inside a body".into(),
                    },
                    span,
                );
                return None;
            }
        };
        Some(Statement::new(kind, span))
    }
}
