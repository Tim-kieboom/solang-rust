mod body;
mod conditionals;
mod primary;
mod var_pattern;

#[cfg(test)]
mod tests;

use ast::{
    BinaryOperator, BinaryOperatorKind, Expression, ExpressionId, TypeNode, UnaryOperator,
    UnaryOperatorKind,
};
use tokenizer::token::{Token, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::{LoopState, Precedence, define_symbols, span::Span};

use crate::{
    parser::FileParser,
    utils::{DOT, SQUARE_OPEN},
};

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_expression_id(
        &mut self,
        end_tokens: &[TokenKind],
    ) -> ast::Result<ExpressionId> {
        let node = self.parse_expression(end_tokens)?;
        let id = self.alloc_expression(node);
        Ok(id)
    }

    pub(super) fn parse_expression(&mut self, end_tokens: &[TokenKind]) -> ast::Result<Expression> {
        self.pratt_parse_expression(end_tokens, Precedence::MIN, None)
    }

    fn pratt_parse_expression(
        &mut self,
        end_tokens: &[TokenKind],
        min_precedence: Precedence,
        primary: Option<Expression>,
    ) -> ast::Result<Expression> {
        let start_span = self.token().span;

        let mut unary_operators = vec![];
        self.collect_unary_operators(&mut unary_operators, start_span);

        let mut left = primary.unwrap_or(self.parse_primary()?);

        loop {
            match self.check_for_end_tokens(end_tokens) {
                LoopState::None => (),
                LoopState::Break => break,
                LoopState::Continue => continue,
            }

            if self.current_is(&TokenKind::EndFile) {
                return Err(ast::Fault::new_error(
                    ast::FaultKind::UnexpectedEndOfFileInExpression,
                    self.span_combine(start_span),
                ));
            }

            match &self.token().kind {
                &DOT | &SQUARE_OPEN => (),
                _ => break,
            }
        }

        left = self.apply_prefix_operators(left, unary_operators);

        loop {
            match self.check_for_end_tokens(end_tokens) {
                LoopState::None => (),
                LoopState::Break => break,
                LoopState::Continue => continue,
            }

            if self.current_is(&TokenKind::EndFile) {
                return Err(ast::Fault::new_error(
                    ast::FaultKind::UnexpectedEndOfFileInExpression,
                    self.span_combine(start_span),
                ));
            }

            let precedence = self.current_precedence();

            // If precedence is lower than the minimum required, or there's no operator, stop
            if precedence.is_none() || precedence < min_precedence {
                break;
            }

            match self.consume_expression_operator(start_span)? {
                ExpressionOperator::Binary(operator) => {
                    let next_min_precedence = precedence.increment();
                    let right =
                        self.pratt_parse_expression(end_tokens, next_min_precedence, None)?;
                    let span = self.span_combine(start_span);
                    left = Expression::new(
                        ast::ExpressionKind::Binary {
                            left: self.krate_mut().expressions.alloc(left),
                            operator,
                            right: self.krate_mut().expressions.alloc(right),
                        },
                        span,
                    );
                }
            }
        }

        Ok(left)
    }

    fn apply_prefix_operators(
        &mut self,
        mut left: Expression,
        prefix_operators: Vec<(Span, UnaryKinds)>,
    ) -> Expression {
        for (span, unary) in prefix_operators.into_iter().rev() {
            let id = self.krate_mut().expressions.alloc(left);
            left = match unary {
                UnaryKinds::UnaryOperator(unary) => Expression::new(
                    ast::ExpressionKind::Unary {
                        left: id,
                        operator: unary,
                    },
                    span,
                ),
                UnaryKinds::Ref { mutable } => {
                    Expression::new(ast::ExpressionKind::Ref { left: id, mutable }, span)
                }
                UnaryKinds::Deref => Expression::new(ast::ExpressionKind::Deref(id), span),
            };
        }

        left
    }

    /// Collect prefix operators before parse_primary so that postfix operators
    /// (`.`, `()`, `[]`) bind tighter — which is standard language semantics.
    /// `@*expr` → outer `@` wraps the result of inner `*`; we apply them in
    /// reverse order below so the outermost prefix wraps the innermost.
    fn collect_unary_operators(&mut self, unarys: &mut Vec<(Span, UnaryKinds)>, start_span: Span) {
        while let TokenKind::Symbol(symbol) = &self.token().kind {
            match self.expect_unary_kind(start_span, *symbol) {
                Ok(unary_kind) => {
                    self.bump();
                    unarys.push((self.span_combine(start_span), unary_kind));
                }
                Err(_) => break,
            }
        }
    }

    fn expect_unary_kind(&mut self, start_span: Span, symbool: Symbol) -> ast::Result<UnaryKinds> {
        let op = match Operator::from_symbool(symbool) {
            Some(val) => val,
            None => {
                return Err(ast::Fault::new_error(
                    ast::FaultKind::InvalidOperator(symbool.as_str().into()),
                    self.span_combine(start_span),
                ));
            }
        };

        if let Some(unary) = op.to_unary() {
            return Ok(UnaryKinds::UnaryOperator(UnaryOperator::new(
                unary,
                self.span_combine(start_span),
            )));
        }

        match op {
            Operator::Mul => Ok(UnaryKinds::Deref),
            Operator::BitAnd => {
                let mutable = matches!(self.peek().kind, TokenKind::Keyword(Keyword::Mut));
                if mutable {
                    self.bump();
                }
                Ok(UnaryKinds::Ref { mutable })
            }
            _ => Err(ast::Fault::new_error(
                ast::FaultKind::InvalidUnaryOperator(op.as_str().into()),
                self.span_combine(start_span),
            )),
        }
    }

    fn consume_expression_operator(&mut self, start_span: Span) -> ast::Result<ExpressionOperator> {
        fn get_invalid_error(token: &Token) -> ast::Result<ExpressionOperator> {
            Err(ast::Fault::new_error(
                ast::FaultKind::InvalidOperator(token.kind.to_string().into_boxed_str()),
                token.span,
            ))
        }

        match &self.token().kind {
            TokenKind::Symbol(symbol) => {
                if let Some(binary) = try_to_binary_operator(symbol) {
                    self.bump();
                    return Ok(ExpressionOperator::Binary(BinaryOperator::new(
                        binary,
                        self.span_combine(start_span),
                    )));
                }

                get_invalid_error(self.token())
            }
            _ => get_invalid_error(self.token()),
        }
    }

    fn check_for_end_tokens(&mut self, end_tokens: &[TokenKind]) -> LoopState {
        if self.current_is_any(end_tokens) {
            return LoopState::Break;
        }

        self.skip_end_lines();
        if self.current_is_any(end_tokens) {
            return LoopState::Break;
        }

        LoopState::None
    }

    fn current_precedence(&mut self) -> Precedence {
        match &self.token().kind {
            TokenKind::Keyword(keyword) => keyword.precedence(),
            TokenKind::Symbol(symbol) => match symbol {
                v if let Some(binary) = try_to_binary_operator(v) => binary.precedence(),
                v if let Some(unary) = try_to_unary_operator(v) => unary.precedence(),
                _ => Precedence::NONE,
            },
            _ => Precedence::NONE,
        }
    }

    fn parse_generic_define(&mut self) -> ast::TryResult<Vec<TypeNode>> {
        todo!()
    }
}

fn try_to_binary_operator(symbol: &Symbol) -> Option<BinaryOperatorKind> {
    Operator::from_symbool(*symbol).and_then(|el| el.to_binary())
}

fn try_to_unary_operator(symbol: &Symbol) -> Option<UnaryOperatorKind> {
    Operator::from_symbool(*symbol).and_then(|el| el.to_unary())
}

enum ExpressionOperator {
    Binary(BinaryOperator),
}

enum UnaryKinds {
    UnaryOperator(UnaryOperator),
    Ref { mutable: bool },
    Deref,
}

define_symbols!(
    /// Binary and unary operators available in the Sol language.
    ///
    /// These operators are used in expressions for arithmetic, logical, bitwise,
    /// and comparison operations.
    pub enum Operator {
        /// logical not `!`
        Not => "!", Symbol::Not,
        /// lvalue(exponent) root rvalue(base) `</`
        Root => "</", Symbol::Root,
        /// multiplication `*`
        Mul => "*", Symbol::Mul,
        /// divide `/`
        Div => "/", Symbol::Div,
        /// modulo `%`
        Mod => "%", Symbol::Rem,
        /// addition `+`
        Add => "+", Symbol::Add,
        /// subtraction `-`
        Sub => "-", Symbol::Sub,

        /// smaller equals `<=`
        LessEq => "<=", Symbol::LesserEQ,
        /// bigger equals `>=`
        GreatEq => ">=", Symbol::GreaterEq,
        // smaller then `<`
        LessThen => "<", Symbol::Lesser,
        // bigger then `>`
        GreatThen => ">", Symbol::Greater,
        /// not equals `!=`
        NotEq => "!=", Symbol::NotEq,
        /// equal `==`
        Eq => "==", Symbol::Eq,

        /// range (`begin..end`)
        Range => "..", Symbol::Range,
        RangeInclusive => "..=", Symbol::RangeInclusive,

        /// bitwise or `|`
        BitOr => "|", Symbol::Or,
        /// bitwise and `&`
        BitAnd => "&", Symbol::And,
        /// bitwise xor `^`
        BitXor => "^", Symbol::Xor,

        /// shift left `<<`
        ShiftLeft => "<<", Symbol::ShiftLeft,
        /// shift right `>>`
        ShiftRight => ">>", Symbol::ShiftRight,
        /// power `**`
        Pow => "**", Symbol::Pow,

        /// logical and `&&`
        LogAnd => "&&", Symbol::LogicalAnd,
        /// logical or `||`
        LogOr => "||", Symbol::LogicalOr,
    }
);
impl Operator {
    fn to_unary(&self) -> Option<UnaryOperatorKind> {
        Some(match self {
            Operator::Not => UnaryOperatorKind::Not,
            Operator::Sub => UnaryOperatorKind::Negative,
            _ => return None,
        })
    }

    fn to_binary(&self) -> Option<BinaryOperatorKind> {
        Some(match self {
            Operator::Eq => BinaryOperatorKind::Eq,
            Operator::Mul => BinaryOperatorKind::Mul,
            Operator::Div => BinaryOperatorKind::Div,
            Operator::Mod => BinaryOperatorKind::Rem,
            Operator::Add => BinaryOperatorKind::Add,
            Operator::Sub => BinaryOperatorKind::Sub,
            Operator::Pow => BinaryOperatorKind::Pow,
            Operator::BitOr => BinaryOperatorKind::Or,
            Operator::Root => BinaryOperatorKind::Root,
            Operator::BitAnd => BinaryOperatorKind::And,
            Operator::BitXor => BinaryOperatorKind::Xor,
            Operator::NotEq => BinaryOperatorKind::NotEq,
            Operator::Range => BinaryOperatorKind::Range,
            Operator::LogOr => BinaryOperatorKind::LogicalOr,
            Operator::LessEq => BinaryOperatorKind::LesserEQ,
            Operator::LessThen => BinaryOperatorKind::Lesser,
            Operator::GreatEq => BinaryOperatorKind::GreaterEq,
            Operator::GreatThen => BinaryOperatorKind::Greater,
            Operator::LogAnd => BinaryOperatorKind::LogicalAnd,
            Operator::ShiftLeft => BinaryOperatorKind::ShiftLeft,
            Operator::ShiftRight => BinaryOperatorKind::ShiftRight,
            Operator::RangeInclusive => BinaryOperatorKind::RangeInclusive,

            Operator::Not => return None,
        })
    }
}
