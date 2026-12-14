pub mod declare;
mod import;
#[cfg(test)]
mod tests;

use ast::{
    AssignType, Declare, DeclareKind, Expression, ExpressionId, Fault, Result, ResultTryErr,
    ResultTryMapNotValue, ResultTryOk, Statement, StatementId, StatementKind, ToResult, TryErr,
    TryError, TryNotValue, TryOk, TypeModifier, TypeNode, Visibility,
};
use tokenizer::token::{Ident, Token, TokenKind, keyword::Keyword};
use utils::{fault::Faultable, mol_error_internal, span::Span};

use crate::{
    FileParser,
    utils::{
        ARROW_LEFT, ASSIGN, CONST, CURLY_CLOSE, CURLY_OPEN, DECLARE, DOT, HASH, MUT, RETURN,
        ROUND_OPEN, SEMI_COLON, STAMENT_END_TOKENS, STAMENT_SKIP_TOKENS, STAR,
    },
};

trait TryAdd {
    fn try_add_visibility(&mut self, visibility: Visibility) -> ast::Result;
    fn try_add_modifier(&mut self, modifier: TypeModifier) -> ast::Result;
}

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_global_statements(&mut self) {
        self.skip_end_lines();

        while !self.current_is(&TokenKind::EndFile) {
            match self.parse_statement_id() {
                Ok(id) => self.items.push(id),
                Err(err) => {
                    self.log_fault(err);
                    self.skip_over_statement();
                }
            }

            if self.current_is(&SEMI_COLON) {
                self.bump();
            }
            self.skip_end_lines();
        }
    }

    pub(super) fn parse_statement_id(&mut self) -> Result<StatementId> {
        let node = self.parse_statement()?;
        Ok(self.krate_mut().statements.alloc(node))
    }

    pub(super) fn parse_statement(&mut self) -> Result<Statement> {
        let snapshot = self.tokens.save_snapshot();

        self.skip_while_any(STAMENT_SKIP_TOKENS);
        let start_span = self.token().span;
        if self.current_is(&HASH) {
            todo!("attribute not yet implemented")
        }

        if self.current_is(&STAR) {
            todo!("deref or deref assign")
        }

        match self.parse_possible_statement(start_span) {
            Ok(statement) => return Ok(statement),
            Err(TryError::Error(err)) => return Err(err),
            Err(TryError::NotValue(_)) => (),
        }

        match self.parse_expression_id(STAMENT_END_TOKENS) {
            Ok(id) => {
                let semicolon = self.ends_semicolon();
                Ok(self.new_statement_expression(id, semicolon))
            }
            Err(err) => {
                self.tokens.load_snapshot(snapshot);
                Err(err)
            }
        }
    }

    fn parse_possible_statement(&mut self, start_span: Span) -> ast::TryResult<Statement> {
        match &self.token().kind {
            &STAR => unreachable!(),
            &ROUND_OPEN => self.try_parse_round_open(start_span),
            &CURLY_OPEN => self.try_parse_curly_open(start_span),
            TokenKind::Keyword(keyword) => self.try_parse_keyword(*keyword, start_span),
            TokenKind::Ident(_) | TokenKind::InternalType(_) => {
                self.try_parse_from_ident(start_span)
            }
            _ => TryNotValue(Fault::empty()),
        }
    }

    fn try_parse_keyword(
        &mut self,
        keyword: Keyword,
        start_span: Span,
    ) -> ast::TryResult<Statement> {
        TryOk(match keyword {
            Keyword::Import => {
                self.parse_import().try_err()?;
                return TryOk(Statement::new(
                    StatementKind::Import,
                    self.span_combine(start_span),
                ));
            }
            Keyword::Mut => self.parse_from_mut(start_span).try_err()?,
            Keyword::Const => self.parse_from_const(start_span).try_err()?,

            Keyword::This => todo!(),
            Keyword::True
            | Keyword::False
            | Keyword::For
            | Keyword::If
            | Keyword::Else
            | Keyword::Match => {
                let id = self.parse_expression_id(STAMENT_END_TOKENS).try_err()?;
                self.new_statement_expression(id, self.current_is(&SEMI_COLON))
            }

            Keyword::Pub => todo!(),
            Keyword::Break => todo!(),
            Keyword::Return => self.parse_return(start_span).try_err()?,
            Keyword::Continue => todo!(),

            Keyword::Limit
            | Keyword::Where
            | Keyword::In
            | Keyword::As
            | Keyword::Copy
            | Keyword::Crate => {
                return TryErr(ast::Fault::new_error(
                    ast::FaultKind::Custom(mol_error_internal!(format!(
                        "keyword `{keyword}` should not be parsed in start of statement",
                    ))),
                    Span::new_error(),
                ));
            }
        })
    }

    fn parse_from_mut(&mut self, start_span: Span) -> ast::Result<Statement> {
        self.expect(&MUT)?;
        let mut statement = self.parse_statement()?;
        statement.try_add_mut()?;
        Ok(statement)

        // let name = self.try_bump_consume_ident()?;

        // let ty = self.try_parse_type().try_ok()?;
        // let assign = match &self.token().kind {
        //     TokenKind::Symbol(symbol) if let Some(assign) = AssignType::from_symbool(*symbol) => {
        //         assign
        //     }
        //     &ROUND_OPEN | &ARROW_LEFT => {
        //         let function = self
        //             .try_parse_function_declare_id(start_span, MODIFIER, name)
        //             .map(|func| Statement::new(StatementKind::Function(func.kind), func.span))
        //             .map_try_not_value(|(err, _ident)| err)
        //             .merge_to_result()?;

        //         self.log_warning(ast::FaultKind::ExplicitMutInFunction, function.span);
        //         return Ok(function);
        //     }
        //     _ => return Err(self.invalid_assign()),
        // };

        // let pattern = if name.as_str() == "_" {
        //     DeclareKind::Discard
        // } else {
        //     DeclareKind::Variable(name)
        // };

        // if assign != AssignType::Assign && assign != AssignType::Declaration {
        //     return Err(self.invalid_assign());
        // }

        // self.bump();
        // let right = self.parse_expression_id(STAMENT_END_TOKENS)?;
        // let declare = Declare::new(pattern, right)
        //     .apply_modifier(MODIFIER)
        //     .apply_type(ty);

        // Ok(Statement::new(
        //     StatementKind::Declare(declare),
        //     self.span_combine(start_span),
        // ))
    }

    fn parse_from_const(&mut self, start_span: Span) -> ast::Result<Statement> {
        self.expect(&CONST)?;
        const MODIFIER: TypeModifier = TypeModifier::Comptime;

        if self.current_is(&ROUND_OPEN) {
            todo!("impl tuple declare")
        }

        if self.current_is(&CURLY_OPEN) {
            todo!("impl nametuple declare")
        }

        let name = self.try_bump_consume_ident()?;
        match &self.token().kind {
            &CURLY_OPEN => todo!("impl struct declare"),
            &ROUND_OPEN | &ARROW_LEFT => self
                .try_parse_function_declare_id(start_span, MODIFIER, name)
                .map(|id| Statement::new(StatementKind::Function(id.kind), id.span))
                .map_try_not_value(|(err, _)| err)
                .merge_to_result(),
            _ => {
                let kind = DeclareKind::Variable(name);
                let ty = self.try_parse_type().try_ok()?;
                let assign = match &self.token().kind {
                    TokenKind::Symbol(symbol)
                        if let Some(assign) = AssignType::from_symbool(*symbol) =>
                    {
                        assign
                    }
                    _ => return Err(self.invalid_assign()),
                };

                if assign != AssignType::Assign && assign != AssignType::Declaration {
                    return Err(self.invalid_assign());
                }

                self.bump();
                let right = self.parse_expression_id(STAMENT_END_TOKENS)?;
                let declare = Declare::new(kind, right)
                    .apply_modifier(MODIFIER)
                    .apply_type(ty);

                Ok(Statement::new(
                    StatementKind::Declare(declare),
                    self.span_combine(start_span),
                ))
            }
        }
    }

    fn invalid_assign(&self) -> ast::Fault {
        Fault::new_error(
            ast::FaultKind::InvalidAssignSymbol(self.token().kind.clone()),
            self.token().span,
        )
    }

    fn try_parse_round_open(&mut self, _start_span: Span) -> ast::TryResult<Statement> {
        todo!("impl tuple pattern")
    }

    fn try_parse_curly_open(&mut self, _start_span: Span) -> ast::TryResult<Statement> {
        todo!("impl named tuple pattern")
    }

    fn try_parse_from_ident(&mut self, start_span: Span) -> ast::TryResult<Statement> {
        let ident = self.try_token_as_ident().try_err()?;
        const SHOULD_PEEK: bool = true;
        self.inner_parse_from_ident(SHOULD_PEEK, ident, None, start_span)
    }

    fn inner_parse_from_ident(
        &mut self,
        should_peek: bool,
        ident: Ident,
        ty: Option<TypeNode>,
        start_span: Span,
    ) -> ast::TryResult<Statement> {
        let token = if should_peek {
            &self.peek()
        } else {
            self.token()
        };

        match &token.kind {
            &ROUND_OPEN => self.parse_any_function().try_err(),
            &DECLARE => {
                if should_peek {
                    self.bump();
                }

                self.parse_declare(ident, ty, start_span).try_err()
            }
            &ASSIGN => {
                if should_peek {
                    self.bump();
                }

                self.expect(&ASSIGN).try_err()?;
                let span = ident.span;
                let left = Expression::new(
                    ast::ExpressionKind::Binding(ast::VariablePattern::Variable(ident)),
                    span,
                );
                let right = self.parse_expression_id(STAMENT_END_TOKENS).try_err()?;
                TryOk(Statement::new(
                    StatementKind::Assign {
                        left: self.krate_mut().expressions.alloc(left),
                        right,
                    },
                    self.span_combine(start_span),
                ))
            }
            TokenKind::Ident(_) | TokenKind::InternalType(_) => {
                if ty.is_some() {
                    return TryErr(Fault::new_error(
                        ast::FaultKind::InvalidForIdent,
                        self.token().span,
                    ));
                }
                const SHOULD_NOT_PEEK: bool = false;

                if should_peek {
                    self.bump();
                }

                let new_type = self.try_parse_type().merge_to_result().try_err()?;
                return self.inner_parse_from_ident(
                    SHOULD_NOT_PEEK,
                    ident,
                    Some(new_type),
                    start_span,
                );
            }
            &DOT => self.parse_extension_functions(start_span, ident).try_err(),
            &CURLY_OPEN => self.parse_ident_curly_open(start_span).try_err(),
            _ => TryNotValue(ast::Fault::new_error(
                ast::FaultKind::InvalidForIdent,
                self.span_combine(start_span),
            )),
        }
    }

    fn parse_ident_curly_open(&mut self, start_span: Span) -> ast::Result<Statement> {
        let snapshot = self.tokens.save_snapshot();
        let Ok(type_name) = self.try_token_as_ident() else {
            self.tokens.load_snapshot(snapshot);
            return self.parse_assign_or_expression(start_span);
        };

        match (
            self.parse_declare_pattern(type_name),
            try_assign_type(self.token()),
        ) {
            (Ok(pattern), Some(AssignType::Assign))
            | (Ok(pattern), Some(AssignType::Declaration)) => {
                self.bump();
                return self.parse_expression_id(STAMENT_END_TOKENS).map(|value| {
                    self.new_declare(Declare::new(pattern, value), self.span_combine(start_span))
                });
            }
            _ => (),
        };

        self.tokens.load_snapshot(snapshot);
        self.parse_assign_or_expression(start_span)
    }

    fn parse_declare(
        &mut self,
        ident: Ident,
        ty: Option<TypeNode>,
        start_span: Span,
    ) -> ast::Result<Statement> {
        self.expect(&DECLARE)?;
        let right = self.parse_expression_id(STAMENT_END_TOKENS)?;

        let declare = Declare::new(DeclareKind::Variable(ident), right).apply_type(ty);
        Ok(Statement::new(
            StatementKind::Declare(declare),
            self.span_combine(start_span),
        ))
    }

    fn parse_extension_functions(&mut self, _start_span: Span) -> ast::Result<Statement> {
        todo!()
    }

    fn skip_over_statement(&mut self) {
        let mut curly_bracket_stack = 0usize;

        while !self.current_is(&TokenKind::EndFile) {
            self.bump();

            if self.current_is(&CURLY_OPEN) {
                curly_bracket_stack = curly_bracket_stack.saturating_add(1)
            }

            if self.current_is(&CURLY_CLOSE) {
                curly_bracket_stack = curly_bracket_stack.saturating_sub(1)
            }

            if self.current_is_any(STAMENT_END_TOKENS) && curly_bracket_stack == 0 {
                if self.current_is(&CURLY_CLOSE) {
                    self.bump();
                }
                return;
            }
        }
    }

    fn new_statement_expression(&self, id: ExpressionId, ends_semicolon: bool) -> Statement {
        let span = self.force_get_expression(id).span;
        Statement {
            span,
            kind: ast::StatementKind::Expression {
                value: id,
                ends_semicolon,
            },
        }
    }

    fn new_declare(&self, declare: Declare, span: Span) -> Statement {
        Statement {
            span,
            kind: ast::StatementKind::Declare(declare),
        }
    }

    fn new_assign(&self, left: ExpressionId, right: ExpressionId) -> Statement {
        let lspan = self.force_get_expression(left).span;
        let rspan = self.force_get_expression(right).span;

        Statement {
            span: lspan.combine(rspan),
            kind: ast::StatementKind::Assign { left, right },
        }
    }

    fn parse_return(&mut self, start_span: Span) -> ast::Result<Statement> {
        self.expect(&RETURN)?;
        if self.current_is_any(STAMENT_END_TOKENS) {
            let value = StatementKind::Return { value: None };
            return Ok(Statement::new(value, self.span_combine(start_span)));
        }

        let value = self.parse_expression_id(STAMENT_END_TOKENS)?;
        let value = StatementKind::Return { value: Some(value) };
        return Ok(Statement::new(value, self.span_combine(start_span)));
    }
}

fn try_assign_type(token: &Token) -> Option<AssignType> {
    match token.kind {
        TokenKind::Symbol(symbol) => AssignType::from_symbool(symbol),
        _ => None,
    }
}

impl TryAdd for Statement {
    fn try_add_visibility(&mut self, visibility: Visibility) -> ast::Result {
        match &mut self.kind {
            StatementKind::Function(function_id) => {
                krate
                    .functions
                    .force_get_mut(*function_id)
                    .signature
                    .write()
                    .map_err(|err| ast::Fault::new_error(err, self.span))?
                    .visibility = visibility
            }
            StatementKind::Declare(declare) => declare.apply_visibility(visibility),

            StatementKind::Import
            | StatementKind::Return { .. }
            | StatementKind::Assign { .. }
            | StatementKind::Expression { .. } => {
                return Err(ast::Fault::new_error(
                    ast::FaultKind::ModifierInvalidInStatement {
                        modifier,
                        tag: self.kind.to_tag_str(),
                    },
                    self.span,
                ));
            }
        }

        Ok(())
    }

    fn try_add_modifier(&mut self, krate: &mut ast::Crate, modifier: TypeModifier) -> ast::Result {
        match &mut self.kind {
            StatementKind::Function(function_id) => {
                krate
                    .functions
                    .force_get_mut(*function_id)
                    .signature
                    .write()
                    .map_err(|err| ast::Fault::new_error(err, self.span))?
                    .modifier = modifier
            }
            StatementKind::Declare(declare) => declare.apply_modifier(modifier),

            StatementKind::Import
            | StatementKind::Return { .. }
            | StatementKind::Assign { .. }
            | StatementKind::Expression { .. } => {
                return Err(ast::Fault::new_error(
                    ast::FaultKind::ModifierInvalidInStatement {
                        modifier,
                        tag: self.kind.to_tag_str(),
                    },
                    self.span,
                ));
            }
        }

        Ok(())
    }
}
