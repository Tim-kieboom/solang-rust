use ast::{AssignOperator, StatementKind as Syntax};
use hir::{Block, ExpressionId, ExpressionKind, Statement, StatementKind};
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

        let statements: Vec<_> = ids
            .iter()
            .filter_map(|statement| self.statement(*statement))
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

    fn statement(&mut self, id: ast::StatementId) -> Option<Statement> {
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
