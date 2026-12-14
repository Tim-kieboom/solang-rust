use ast::{
    DeclarePattern, Expression, ExpressionId, For, IfBranch, ResultTryErr, ResultTryNotValue,
    ResultTryOk, TryOk,
};
use utils::fault::Faultable;

use crate::{
    parser::FileParser,
    utils::{COMMA, CURLY_OPEN, ELSE, FOR, IF, IN, LIMIT, STAMENT_END_TOKENS},
};

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(crate) fn parse_if(&mut self) -> ast::Result<Expression> {
        let start_span = self.token().span;
        self.expect(&IF)?;

        let condition = match self.parse_expression_id(&[CURLY_OPEN]) {
            Ok(val) => val,
            Err(err) => {
                self.log_fault(err);
                self.skip_till(&[CURLY_OPEN]);
                ExpressionId::ERROR
            }
        };

        let then = self.parse_body()?;
        let mut if_ = ast::If {
            condition,
            then,
            branch: None,
        };

        self.parse_if_arms(&mut if_.branch)?;
        Ok(Expression::new(
            ast::ExpressionKind::If(if_),
            self.span_combine(start_span),
        ))
    }

    pub(crate) fn parse_match(&mut self) -> ast::Result<Expression> {
        todo!()
    }

    pub(crate) fn parse_for(&mut self) -> ast::Result<Expression> {
        let start_span = self.token().span;
        self.expect(&FOR)?;

        let condition = match &self.token().kind {
            &CURLY_OPEN => ast::ForKind::Loop,
            _ => {
                let snapshot = self.tokens.save_snapshot();

                match self.try_parse_foreach_condition().try_ok()? {
                    Some(foreach) => foreach,
                    None => {
                        self.tokens.load_snapshot(snapshot);
                        let value = self.parse_expression_id(&[CURLY_OPEN, LIMIT])?;
                        if self.current_is(&LIMIT) {
                            self.bump();
                            todo!("impl limit")
                        }
                        ast::ForKind::While(value)
                    }
                }
            }
        };

        let body = self.parse_body()?;
        Ok(Expression::new(
            ast::ExpressionKind::For(For {
                body,
                kind: condition,
            }),
            self.span_combine(start_span),
        ))
    }

    fn try_parse_foreach_condition(&mut self) -> ast::TryResult<ast::ForKind> {
        let first_modifier = self.try_bump_modifier().unwrap_or(ast::TypeModifier::Immut);
        let first_ident = self.try_bump_consume_ident().try_not_value()?;
        let first_type = self.try_parse_type().try_ok().try_err()?;

        if self.current_is(&IN) {
            self.bump();
            let collection = self.parse_expression_id(&[CURLY_OPEN, LIMIT]).try_err()?;
            if self.current_is(&LIMIT) {
                todo!("impl limit")
            }

            let element = DeclarePattern {
                ty: first_type,
                kind: ast::DeclareKind::Variable(first_ident),
                modifier: first_modifier,
            };
            return TryOk(ast::ForKind::Foreach {
                index: None,
                element,
                collection,
            });
        }

        self.expect(&COMMA).try_err()?;
        let second_modifier = self.try_bump_modifier().unwrap_or(ast::TypeModifier::Immut);
        let second_ident = self.try_bump_consume_ident().try_not_value()?;
        let second_type = self.try_parse_type().try_ok().try_err()?;

        self.expect(&IN).try_err()?;
        let collection = self.parse_expression_id(&[CURLY_OPEN, LIMIT]).try_err()?;
        if self.current_is(&LIMIT) {
            todo!("impl limit")
        }

        let index = DeclarePattern {
            ty: first_type,
            modifier: first_modifier,
            kind: ast::DeclareKind::Variable(first_ident),
        };

        let element = DeclarePattern {
            ty: second_type,
            modifier: second_modifier,
            kind: ast::DeclareKind::Variable(second_ident),
        };
        TryOk(ast::ForKind::Foreach {
            element,
            collection,
            index: Some(index),
        })
    }

    fn parse_if_arms(&mut self, head: &mut Option<IfBranch>) -> ast::Result {
        let mut tail = head;
        let mut has_else = false;

        loop {
            let snapshot = self.tokens.save_snapshot();
            self.skip_while_any(STAMENT_END_TOKENS);

            let start_span = self.token().span;
            if !self.current_is(&ELSE) {
                self.tokens.load_snapshot(snapshot);
                return Ok(());
            }

            if has_else {
                return Err(ast::Fault::new_error(
                    ast::FaultKind::DuplicateElseBranch,
                    start_span,
                ));
            }

            self.bump();
            let if_branch = if self.current_is(&IF) {
                self.bump();
                let condition = self.parse_expression_id(&[CURLY_OPEN])?;
                let then = self.parse_body()?;
                IfBranch::If(Box::new(ast::If {
                    condition,
                    then,
                    branch: None,
                }))
            } else {
                has_else = true;
                let body = self.parse_body()?;
                IfBranch::Else(body)
            };

            *tail = Some(if_branch);
            tail = match try_next_mut(tail.as_mut().expect("just made Some(_)")) {
                Some(val) => val,
                None => return Ok(()),
            };
        }
    }
}

fn try_next_mut(arm: &mut IfBranch) -> Option<&mut Option<IfBranch>> {
    match arm {
        IfBranch::If(arm) => Some(&mut arm.branch),
        IfBranch::Else(_) => None,
    }
}
