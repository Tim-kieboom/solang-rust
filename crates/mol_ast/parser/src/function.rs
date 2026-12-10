use ast::{
    Expression, Function, FunctionId, FunctionKind, FunctionSignature, Generic, Parameter,
    ResultTryErr, ResultTryNotValue, Spanned, Statement, ToResult, TryErr, TryOk, TypeModifier,
};
use tokenizer::token::{Ident, TokenKind, internal_type::InternalType, keyword::Keyword};
use utils::span::Span;

use crate::{
    parser::FileParser,
    utils::{ARROW_LEFT, ARROW_RIGHT, COLON, COMMA, ROUND_OPEN},
};

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_any_function(&mut self) -> ast::Result<Statement> {
        todo!()
    }

    pub(super) fn try_parse_function_call(
        &mut self,
        _start_span: Span,
        _name: &Ident,
    ) -> ast::TryResult<Expression> {
        todo!()
    }

    pub(super) fn parse_function_declare_id(
        &mut self,
        start_span: Span,
        modifier: TypeModifier,
        name: Ident,
    ) -> ast::TryResult<Spanned<FunctionId>> {
        let function = self.parse_function_declare(start_span, modifier, name)?;
        let kind = self.krate_mut().functions.alloc(function.kind);
        TryOk(Spanned {
            kind,
            span: function.span,
        })
    }

    pub(super) fn parse_function_declare(
        &mut self,
        start_span: Span,
        modifier: TypeModifier,
        name: Ident,
    ) -> ast::TryResult<Spanned<Function>> {
        let _snapshot = self.tokens.save_snapshot();
        self.inner_function_declare(start_span, modifier, name)?;
        todo!()
    }

    fn inner_function_declare(
        &mut self,
        start_span: Span,
        modifier: TypeModifier,
        name: Ident,
    ) -> ast::TryResult<Spanned<Function>> {
        let _signature = self.try_parse_signature(start_span, modifier, name);
        todo!()
    }

    fn try_parse_signature(
        &mut self,
        start_span: Span,
        modifier: TypeModifier,
        name: Ident,
    ) -> ast::TryResult<FunctionSignature> {
        let snapshot = self.tokens.save_snapshot();
        let result = self.inner_parse_signature(start_span, modifier, name);
        if result.is_err() {
            self.tokens.load_snapshot(snapshot);
        }
        result
    }

    fn inner_parse_signature(
        &mut self,
        _start_span: Span,
        _modifier: TypeModifier,
        _name: Ident,
    ) -> ast::TryResult<FunctionSignature> {
        self.expect_any(&[ROUND_OPEN, ARROW_LEFT]).try_not_value()?;

        let _generics = self
            .parse_generic_declare()
            .try_not_value()?
            .unwrap_or(vec![]);

        self.expect(&ROUND_OPEN).try_err()?;
        let (_parameters, _function_kind) = self.try_parse_parameters()?;
        let _return_type = match self.try_parse_type() {
            Ok(ty) => ty,
            Err(ast::TryError::NotValue(_)) => ast::TypeNode::Internal(InternalType::None),
            Err(ast::TryError::Error(err)) => return TryErr(err),
        };

        // let generics = match self.
        todo!()
    }

    fn try_parse_parameters(&mut self) -> ast::TryResult<(Vec<Parameter>, FunctionKind)> {
        todo!()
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
