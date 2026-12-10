use ast::{Binding, Expression, TryErr, TryNotValue, TypeModifier};
use tokenizer::token::{Literal, TokenKind, keyword::Keyword};
use utils::span::Span;

use crate::{
    parser::FileParser,
    utils::{ARROW_LEFT, CURLY_OPEN, ROUND_CLOSE, ROUND_OPEN, SQUARE_OPEN},
};

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_primary(&mut self) -> ast::Result<Expression> {
        let start_span = self.token().span;

        if self.current_is(&ROUND_OPEN) && self.peek_is(&ROUND_CLOSE) {
            self.bump();
            self.bump();
            return Ok(Expression::new(
                ast::ExpressionKind::None,
                self.span_combine(start_span),
            ));
        }

        if matches!(self.token().kind, TokenKind::Literal(_)) {
            let token = self.bump_consume();
            let literal = match token.kind {
                TokenKind::Literal(val) => val,
                _ => unreachable!(),
            };

            return Ok(Expression::new(
                ast::ExpressionKind::Literal(literal),
                token.span,
            ));
        }

        let expression = match &self.token().kind {
            &CURLY_OPEN => {
                let body = self.parse_body(None)?;
                Expression::new(
                    ast::ExpressionKind::Body(body),
                    self.span_combine(start_span),
                )
            }
            &SQUARE_OPEN => {
                todo!("array")
            }
            &ROUND_OPEN => {
                todo!("tuple")
            }
            TokenKind::Ident(_) => self.parse_primary_ident(start_span)?,
            TokenKind::InternalType(_) => todo!(),
            TokenKind::Keyword(_) => todo!(),
            other => {
                return Err(ast::Fault::new_error(
                    ast::FaultKind::InvalidExpressionStart(other.to_string().into()),
                    start_span,
                ));
            }
        };

        Ok(expression)
    }

    fn parse_primary_ident(&mut self, start_span: Span) -> ast::Result<Expression> {
        if let Some(primary) = self.parse_keyword_primary(start_span)? {
            return Ok(primary);
        }

        let ident = self.try_bump_consume_ident()?;
        let span = ident.span;

        let peek = self.peek();
        match &self.token().kind {
            &ROUND_OPEN | &ARROW_LEFT => match self.try_parse_function_call(start_span, &ident) {
                Ok(val) => return Ok(val),
                Err(ast::TryError::NotValue(_)) => (),
                Err(ast::TryError::Error(err)) => return Err(err),
            },
            _ => (),
        };

        let variable = Binding::Variable(ident);
        Ok(Expression::new(
            ast::ExpressionKind::Binding(variable),
            span,
        ))
    }

    fn parse_keyword_primary(&mut self, start_span: Span) -> ast::Result<Option<Expression>> {
        let TokenKind::Keyword(keyword) = self.token().kind else {
            return Ok(None);
        };

        Ok(Some(match keyword {
            Keyword::If => self.parse_if()?,
            Keyword::Match => self.parse_match()?,
            Keyword::For => self.parse_for()?,

            Keyword::True | Keyword::False => {
                let value = keyword == Keyword::True;
                self.bump();
                Expression::new(
                    ast::ExpressionKind::Literal(Literal::Bool(value)),
                    self.token().span,
                )
            }

            Keyword::Break | Keyword::Return | Keyword::Continue => {
                return Err(ast::Fault::new_error(
                    ast::FaultKind::KeywordNotAllowedInExpression(keyword),
                    self.token().span,
                ));
            }

            _ => return Ok(None),
        }))
    }
}
