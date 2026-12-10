use ast::{Expression, ResultTryOk, VariablePattern};
use tokenizer::token::{Ident, Literal, TokenKind, keyword::Keyword};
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
                let body = self.parse_body()?;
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
            TokenKind::InternalType(ty) => {
                let type_str = ty.as_str();
                let name = Ident::new(self.factory, type_str, start_span);
                self.bump();
                if self.current_is(&ARROW_LEFT) {
                    _ = self.parse_generic_define().try_ok()?;
                }
                let variable = ast::VariablePattern::Variable {
                    name,
                    modifier: ast::TypeModifier::Immut,
                };
                Expression::new(ast::ExpressionKind::Binding(variable), start_span)
            }
            TokenKind::Keyword(keyword) => {
                let keyword = *keyword;
                match self.parse_keyword_primary()? {
                    Some(val) => val,
                    None => {
                        return Err(ast::Fault::new_error(
                            ast::FaultKind::InvalidExpressionStart(keyword.as_str().into()),
                            start_span,
                        ));
                    }
                }
            }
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
        if let Some(primary) = self.parse_keyword_primary()? {
            return Ok(primary);
        }

        let name = self.try_bump_consume_ident()?;
        let span = name.span;

        match &self.token().kind {
            &ROUND_OPEN | &ARROW_LEFT => match self.try_parse_function_call(start_span, &name) {
                Ok(val) => return Ok(val),
                Err(ast::TryError::NotValue(_)) => (),
                Err(ast::TryError::Error(err)) => return Err(err),
            },
            _ => (),
        };

        let variable = VariablePattern::Variable {
            name,
            modifier: ast::TypeModifier::Immut,
        };
        Ok(Expression::new(
            ast::ExpressionKind::Binding(variable),
            span,
        ))
    }

    fn parse_keyword_primary(&mut self) -> ast::Result<Option<Expression>> {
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
