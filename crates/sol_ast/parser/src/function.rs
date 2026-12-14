use ast::{
    Argument, Body, Expression, ExpressionKind, Fault, Function, FunctionId, FunctionKind, Generic,
    InnerFunctionSignature, Parameter, ResultTryErr, ResultTryMapNotValue, ResultTryNotValue,
    Spanned, Statement, ThisType, ToResult, TryErr, TryError, TryNotValue, TryOk, TypeModifier,
    TypeNode, Visibility,
};
use tokenizer::{
    Snapshot,
    token::{Ident, TokenKind, internal_type::InternalType, keyword::Keyword},
};
use utils::{LoopState, collections::array::Arr, fault::Faultable, span::Span};

use crate::{
    parser::FileParser,
    utils::{
        ARROW_LEFT, ARROW_RIGHT, ASSIGN, COLON, COMMA, CURLY_OPEN, DOT, LAMBDA_ARROW, MUT, REF,
        ROUND_CLOSE, ROUND_OPEN, SEMI_COLON, STAMENT_END_TOKENS, THIS,
    },
};

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_any_function(&mut self) -> ast::Result<Statement> {
        let modifier = self.try_bump_modifier().unwrap_or(TypeModifier::Mut);
        let ident = self.try_bump_consume_ident()?;
        let span = self.token().span;

        let function_id = self.try_parse_function_declare_id(ident.span, modifier, ident.clone());
        match function_id {
            Ok(id) => Ok(Statement::new(
                ast::StatementKind::Function(id.kind),
                id.span,
            )),
            Err(ast::TryError::Error(err)) => Err(err),
            Err(ast::TryError::NotValue((_err, ident))) => self
                .try_parse_function_call(span, ident)
                .map_try_not_value(|(err, _)| err)
                .merge_to_result()
                .map(|value| {
                    let span = value.span;
                    let id = self.krate_mut().expressions.alloc(value);
                    Statement::new(
                        ast::StatementKind::Expression {
                            value: id,
                            ends_semicolon: self.current_is(&SEMI_COLON),
                        },
                        span,
                    )
                }),
        }
    }

    pub(super) fn try_parse_function_call(
        &mut self,
        start_span: Span,
        name: Ident,
    ) -> ast::TryResult<Expression, (Fault, Ident)> {
        if !self.current_is_any(&[ROUND_OPEN, ARROW_LEFT]) {
            return TryNotValue((self.get_expect_any_error(&[ROUND_OPEN, ARROW_LEFT]), name));
        }

        let generics = if self.current_is(&ARROW_LEFT) {
            match self.parse_generic_define() {
                Ok(v) => v,
                Err(TryError::Error(err)) => return TryErr(err),
                Err(TryError::NotValue(err)) => return TryNotValue((err, name)),
            }
        } else {
            vec![]
        };

        self.try_parse_function_call_generics(start_span, name, generics.into())
    }

    pub(super) fn try_parse_function_call_generics(
        &mut self,
        start_span: Span,
        name: Ident,
        generics: Vec<TypeNode>,
    ) -> ast::TryResult<Expression, (Fault, Ident)> {
        let snapshot = self.tokens.save_snapshot();
        let result = self.inner_function_call(start_span, name, generics);
        if result.is_err() {
            self.tokens.load_snapshot(snapshot);
        }

        result
    }

    pub(super) fn try_parse_function_declare_id(
        &mut self,
        start_span: Span,
        modifier: TypeModifier,
        name: Ident,
    ) -> ast::TryResult<Spanned<FunctionId>, (ast::Fault, Ident)> {
        let function = self.try_parse_function_declare(start_span, modifier, name)?;
        let kind = self.krate_mut().functions.alloc(function.kind);
        TryOk(Spanned {
            kind,
            span: function.span,
        })
    }

    pub(super) fn try_parse_function_declare(
        &mut self,
        start_span: Span,
        modifier: TypeModifier,
        name: Ident,
    ) -> ast::TryResult<Spanned<Function>, (ast::Fault, Ident)> {
        let snapshot = self.tokens.save_snapshot();
        match self.inner_function_declare(start_span, modifier, name) {
            Ok(v) => TryOk(v),
            Err(TryError::Error(err)) => TryErr(err),
            Err(TryError::NotValue(err)) => {
                self.tokens.load_snapshot(snapshot);
                TryNotValue(err)
            }
        }
    }

    fn inner_function_call(
        &mut self,
        start_span: Span,
        name: Ident,
        generics: Vec<TypeNode>,
    ) -> ast::TryResult<Expression, (Fault, Ident)> {
        if !self.current_is(&ROUND_OPEN) {
            return TryNotValue((self.get_expect_error(&CURLY_OPEN), name));
        }

        let arguments = self.parse_arguments().try_err()?;
        let call = ExpressionKind::Call {
            name,
            callee: None,
            args: arguments.into(),
        };
        TryOk(Expression::new(call, self.span_combine(start_span)))
    }

    fn inner_function_declare(
        &mut self,
        start_span: Span,
        modifier: TypeModifier,
        name: Ident,
    ) -> ast::TryResult<Spanned<Function>, (ast::Fault, Ident)> {
        let signature = self.try_parse_signature(start_span, modifier, name)?;

        let body = if self.current_is(&LAMBDA_ARROW) {
            self.bump();
            self.skip_end_lines();
            let value = self.parse_expression_id(STAMENT_END_TOKENS).try_err()?;
            let span = self.krate().expressions.force_get(value).span;
            let statement = Statement::new(
                ast::StatementKind::Expression {
                    value,
                    ends_semicolon: self.current_is(&SEMI_COLON),
                },
                span,
            );

            let statement_id = self.krate_mut().statements.alloc(statement);
            self.krate_mut().bodies.alloc_new(|id| Body {
                id,
                span,
                statements: vec![statement_id].into(),
            })
        } else {
            match self.parse_body() {
                Ok(id) => id,
                Err(err) if signature.parameters.is_empty() => {
                    return TryNotValue((err, signature.name));
                }
                Err(err) => return TryErr(err),
            }
        };

        let span = signature.span;
        Ok(Spanned {
            span,
            kind: Function::new(signature, body),
        })
    }

    fn try_parse_signature(
        &mut self,
        start_span: Span,
        modifier: TypeModifier,
        name: Ident,
    ) -> ast::TryResult<InnerFunctionSignature, (ast::Fault, Ident)> {
        let snapshot = self.tokens.save_snapshot();
        let result = self.inner_parse_signature(start_span, modifier, name);
        if result.is_err() {
            self.tokens.load_snapshot(snapshot);
        }
        result
    }

    fn inner_parse_signature(
        &mut self,
        start_span: Span,
        modifier: TypeModifier,
        name: Ident,
    ) -> ast::TryResult<InnerFunctionSignature, (ast::Fault, Ident)> {
        if !self.current_is_any(&[ROUND_OPEN, ARROW_LEFT]) {
            let err = self.get_expect_any_error(&[ROUND_OPEN, ARROW_LEFT]);
            return TryNotValue((err, name));
        }

        let generics = match self.parse_generic_declare() {
            Ok(v) => v.unwrap_or(vec![]),
            Err(err) => return TryNotValue((err, name)),
        };

        let (parameters, kind) = match self.try_parse_parameters() {
            Ok(v) => v,
            Err(TryError::Error(err)) => return TryErr(err),
            Err(TryError::NotValue(err)) => return TryNotValue((err, name)),
        };

        let return_type = match self.try_parse_type() {
            Ok(ty) => ty,
            Err(ast::TryError::NotValue(_)) => ast::TypeNode::Internal(InternalType::None),
            Err(ast::TryError::Error(err)) => return TryErr(err),
        };

        Ok(InnerFunctionSignature {
            name,
            kind,
            modifier,
            return_type,
            generics: generics.into(),
            parameters: parameters.into(),
            visibility: Visibility::default(),
            span: self.span_combine(start_span),
        })
    }

    fn try_parse_parameters(&mut self) -> ast::TryResult<(Vec<Parameter>, FunctionKind)> {
        let snapshot = self.tokens.save_snapshot();
        let result = self.inner_parameters();
        if result.is_err() {
            self.tokens.load_snapshot(snapshot);
        }
        result
    }

    fn parse_arguments(&mut self) -> ast::Result<Vec<Argument>> {
        self.expect(&ROUND_OPEN)?;
        if self.current_is(&ROUND_CLOSE) {
            self.bump();
            return Ok(vec![]);
        }

        let mut values = vec![];
        loop {
            let name = if self.peek().kind == COLON {
                let name = self.try_bump_consume_ident()?;
                self.expect(&COLON)?;
                Some(name)
            } else {
                None
            };

            if self.current_is(&ROUND_CLOSE) {
                break;
            }

            let value = self.parse_expression_id(&[COMMA, ROUND_CLOSE])?;
            values.push(Argument { name, value });
            if !self.current_is(&COMMA) {
                break;
            }

            self.bump();
        }

        self.expect(&ROUND_CLOSE)?;
        Ok(values)
    }

    fn inner_parameters(&mut self) -> ast::TryResult<(Vec<Parameter>, FunctionKind)> {
        self.expect(&ROUND_OPEN).try_err()?;

        let mut parameters = vec![];
        let mut function_kind = FunctionKind::Normal;

        loop {
            self.skip_end_lines();
            if self.current_is(&ROUND_CLOSE) {
                break;
            }

            match self.inner_parameter_this(&mut function_kind, &mut parameters)? {
                LoopState::None => (),
                LoopState::Break => break,
                LoopState::Continue => continue,
            }

            let modifier = self.try_bump_modifier().unwrap_or(TypeModifier::Immut);
            let name = self.try_bump_consume_ident().try_not_value()?;

            let ty = self.try_parse_type()?;
            let default = if self.current_is(&ASSIGN) {
                self.bump();
                Some(self.parse_expression_id(&[COMMA, ROUND_CLOSE]).try_err()?)
            } else {
                None
            };

            parameters.push(Parameter {
                ty,
                name,
                default,
                mutable: modifier.to_mutable(),
            });

            if !self.current_is(&COMMA) {
                break;
            }

            self.bump();
        }

        self.expect(&ROUND_CLOSE).try_err()?;
        Ok((parameters.into(), function_kind))
    }

    fn inner_parameter_this(
        &mut self,
        kind: &mut FunctionKind,
        parameters: &mut Vec<Parameter>,
    ) -> ast::TryResult<LoopState> {
        let mut is_ref_prefix = false;
        let this = match &self.token().kind {
            &THIS => ThisType::HAS_THIS,
            &REF => {
                let mut this = ThisType::HAS_THIS.add(ThisType::HAS_REF);
                is_ref_prefix = true;
                self.bump();
                if self.current_is(&MUT) {
                    self.bump();
                    this = this.add(ThisType::HAS_MUT);
                }

                this
            }
            _ => ThisType::NONE,
        };

        if is_ref_prefix && !self.current_is(&THIS) {
            let mutable = this.as_mutable();
            let name = self.try_bump_consume_ident().try_not_value()?;
            if self.current_is(&COLON) {
                return TryNotValue(self.get_expect_error(&COLON));
            }

            self.bump();
            let ty = self.try_parse_type()?;
            parameters.push(Parameter {
                default: None,
                mutable,
                name,
                ty,
            });

            self.skip_end_lines();
            return if self.current_is(&ROUND_CLOSE) {
                TryOk(LoopState::Break)
            } else {
                self.expect(&COMMA).try_err()?;
                TryOk(LoopState::Continue)
            };
        }

        if this != ThisType::NONE {
            if !matches!(kind, FunctionKind::Normal) {
                return TryErr(ast::Fault::new_error(
                    ast::FaultKind::DuplicateThisParameter,
                    self.token().span,
                ));
            }

            let ty = TypeNode::Internal(InternalType::None);

            *kind = FunctionKind::Method { ty, this };
            self.expect(&THIS).try_err()?;

            return match &self.token().kind {
                &ROUND_CLOSE => TryOk(LoopState::Break),
                &COMMA => {
                    self.bump();
                    TryOk(LoopState::Continue)
                }
                _ => TryErr(self.get_expect_any_error(&[COMMA, ROUND_CLOSE])),
            };
        }

        TryOk(LoopState::None)
    }

    fn parse_where_clause(&mut self, mut generics: Vec<Generic>) -> ast::Result<Vec<Generic>> {
        if !self.current_is(&TokenKind::Keyword(Keyword::Where)) {
            return Ok(generics);
        }

        self.bump();
        while !self.current_is(&TokenKind::EndFile) {
            self.skip_end_lines();
            let name = self.try_bump_consume_ident()?;

            self.expect(&COLON)?;
            let bound = self.try_parse_type().merge_to_result()?;

            match generics
                .iter_mut()
                .find(|g| g.name.as_str() == name.as_str())
            {
                Some(existing) => {
                    if existing.bound.is_none() {
                        existing.bound = Some(bound)
                    }
                }
                None => generics.push(Generic {
                    name,
                    bound: Some(bound),
                }),
            }

            self.skip_end_lines();
            if !self.current_is(&COMMA) {
                break;
            }
            self.bump();
        }

        Ok(generics)
    }

    pub(super) fn parse_generic_declare(&mut self) -> ast::Result<Option<Vec<Generic>>> {
        if !self.current_is(&ARROW_LEFT) {
            return Ok(None);
        }

        self.bump();
        let mut generics = vec![];
        while !self.current_is(&TokenKind::EndFile) {
            let name = self.try_bump_consume_ident()?;
            let bound = if self.current_is(&COLON) {
                self.bump();
                Some(self.try_parse_type().merge_to_result()?)
            } else {
                None
            };

            generics.push(ast::Generic { name, bound });
            if self.current_is(&ARROW_RIGHT) {
                self.bump();
                break;
            }
            self.expect(&COMMA)?;
        }
        return Ok(Some(generics));
    }
}
