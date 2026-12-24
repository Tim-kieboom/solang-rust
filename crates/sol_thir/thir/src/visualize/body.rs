//! Typed bodies in sol syntax. A local is written with its type and a number with its type as a suffix.

use ast::visualize::write_literal;
use vocab::Literal;

use crate::{Body, ExpressionId, ExpressionKind, Local, Statement, Type, TypeId};

use super::Printer;

impl Printer<'_> {
    pub(super) fn expression(&mut self, body: &Body, id: ExpressionId) {
        let expression = body.expression(id);
        match &expression.kind {
            ExpressionKind::Unit => self.write("()"),
            ExpressionKind::Discard => self.write("_"),
            ExpressionKind::Literal(literal) => self.literal(literal, expression.r#type),
            ExpressionKind::Local(local) => self.write(body.local(*local).name.as_str()),
            ExpressionKind::This => self.write("this"),
            ExpressionKind::Unary {
                operator, operand, ..
            } => {
                self.write(operator.as_str());
                self.operand(body, *operand);
            }
            ExpressionKind::Binary {
                operator,
                left,
                right,
                ..
            } => {
                self.operand(body, *left);
                self.writer
                    .write_fmt(format_args!(" {} ", operator.as_str()));
                self.operand(body, *right);
            }
            ExpressionKind::Assign { left, right } => {
                self.expression(body, *left);
                self.write(" = ");
                self.expression(body, *right);
            }
            ExpressionKind::AssignOperator {
                operator,
                left,
                right,
                ..
            } => {
                self.expression(body, *left);
                self.writer
                    .write_fmt(format_args!(" {}= ", operator.as_str()));
                self.expression(body, *right);
            }
            ExpressionKind::Block { statements, tail } => self.block(body, statements, *tail),
            ExpressionKind::Error => self.write("<error>"),
        }
    }

    /// An operand, in parentheses when it is a binary expression itself.
    fn operand(&mut self, body: &Body, id: ExpressionId) {
        let nested = matches!(body.expression(id).kind, ExpressionKind::Binary { .. });
        if nested {
            self.write("(");
        }
        self.expression(body, id);
        if nested {
            self.write(")");
        }
    }

    fn block(&mut self, body: &Body, statements: &[Statement], tail: Option<ExpressionId>) {
        if statements.is_empty() && tail.is_none() {
            self.write("{}");
            return;
        }
        self.write("{");
        self.writer.enter();
        for statement in statements {
            self.writer.newline();
            self.statement(body, statement);
        }
        if let Some(tail) = tail {
            self.writer.newline();
            self.expression(body, tail);
        }
        self.writer.leave();
        self.writer.newline();
        self.write("}");
    }

    fn statement(&mut self, body: &Body, statement: &Statement) {
        match statement {
            Statement::Let { local, initializer } => {
                match local {
                    Some(local) => self.declared(body.local(*local)),
                    None => self.write("_"),
                }
                self.write(" := ");
                self.expression(body, *initializer);
            }
            Statement::Expression(expression) => self.expression(body, *expression),
        }
    }

    fn declared(&mut self, local: &Local) {
        if local.mutable.is_mut() {
            self.write("mut ");
        }
        self.write(local.name.as_str());
        self.write(" ");
        self.ty(local.r#type);
    }

    fn literal(&mut self, literal: &Literal, r#type: TypeId) {
        write_literal(&mut self.writer, literal);
        let unsuffixed = matches!(
            literal,
            Literal::Int(_) | Literal::Uint(_) | Literal::Float(_)
        );
        if unsuffixed && let Type::Primitive(_) = self.types.get(r#type) {
            self.ty(r#type);
        }
    }
}
