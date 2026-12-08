use std::iter;

use ast::{
    AssignType, BinaryOperator, BinaryOperatorKind, DeclarePattern, Expression, ExpressionId,
    Fault, Statement,
};
use tokenizer::token::{Ident, TokenKind};
use utils::span::Span;

use crate::{
    parser::FileParser,
    utils::{CURLY_CLOSE, CURLY_OPEN, SEMI_COLON, STAMENT_END_TOKENS},
};

pub fn create_assignment_tokens() -> Vec<tokenizer::token::TokenKind> {
    AssignType::SYMBOL_VALUES
        .iter()
        .copied()
        .map(TokenKind::Symbol)
        .chain(iter::once(TokenKind::EndLine))
        .chain(iter::once(SEMI_COLON))
        .chain(iter::once(CURLY_CLOSE))
        .chain(iter::once(TokenKind::EndFile))
        .collect()
}

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_assign_or_expression(
        &mut self,
        start_span: Span,
    ) -> ast::Result<Statement> {
        let left = self.parse_expression_id(self.assignment_tokens)?;
        if self.current_is_any(STAMENT_END_TOKENS) {
            let semicolon = self.current_is(&SEMI_COLON);
            return Ok(self.new_statement_expression(left, semicolon));
        }

        let assign_token = self.bump_consume();
        let assign = match assign_token.kind {
            TokenKind::Symbol(symbol) if AssignType::from_symbool(symbol).is_some() => {
                AssignType::from_symbool(symbol).expect("just checked is Some(_)")
            }
            _ => {
                let kind = ast::FaultKind::ExpectedAssignSymbol(assign_token.kind);
                return Err(Fault::new_error(kind, self.span_combine(start_span)));
            }
        };

        let right = self.parse_expression_id(STAMENT_END_TOKENS)?;
        let right = resolve_assign_type(self.krate_mut(), left, assign, right, assign_token.span);

        if self.current_is(&SEMI_COLON) {
            self.bump();
        }

        Ok(self.new_assign(left, right))
    }

    pub(super) fn parse_declare_pattern(
        &mut self,
        type_name: Ident,
    ) -> ast::Result<DeclarePattern> {
        self.expect(&CURLY_OPEN)?;

        todo!()
    }
}

fn resolve_assign_type(
    krate: &mut ast::Crate,
    left: ExpressionId,
    assign: AssignType,
    right: ExpressionId,
    span: Span,
) -> ExpressionId {
    let rspan = match krate.expressions.get(right) {
        Ok(val) => val.span,
        Err(_) => {
            debug_assert!(false, "{right:?} not found");
            return ExpressionId::ERROR;
        }
    };
    let full_span = span.combine(rspan);
    let operator = match assign {
        AssignType::AddAssign => BinaryOperator::new(BinaryOperatorKind::Add, span),
        AssignType::SubAssign => BinaryOperator::new(BinaryOperatorKind::Sub, span),
        AssignType::MulAssign => BinaryOperator::new(BinaryOperatorKind::Mul, span),
        AssignType::DivAssign => BinaryOperator::new(BinaryOperatorKind::Div, span),
        AssignType::ModAssign => BinaryOperator::new(BinaryOperatorKind::Rem, span),
        AssignType::BitOrAssign => BinaryOperator::new(BinaryOperatorKind::Or, span),
        AssignType::BitXorAssign => BinaryOperator::new(BinaryOperatorKind::Xor, span),
        AssignType::BitAndAssign => BinaryOperator::new(BinaryOperatorKind::And, span),
        AssignType::Assign | AssignType::Declaration => return right,
    };

    krate.expressions.alloc(Expression::new(
        ast::ExpressionKind::Binary {
            left,
            operator,
            right,
        },
        full_span,
    ))
}
