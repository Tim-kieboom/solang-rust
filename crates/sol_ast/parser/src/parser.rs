use ast::{Expression, ExpressionId, TypeModifier};
use tokenizer::{
    TokenStream,
    token::{Ident, Token, TokenKind},
};
use utils::{
    collections::shared_str::SharedStrFactory,
    fault::Faultable,
    span::{FileId, Span},
};

use crate::utils::{CONST, MUT, SEMI_COLON};

pub struct FileParser<'ctx, 'src> {
    pub(super) crate_id: ast::CrateId,
    pub(super) context: &'ctx mut ast::GlobalContext,
    pub(super) tokens: TokenStream<'src>,
    pub(super) imports: Vec<ast::Import>,
    pub(super) items: Vec<ast::StatementId>,
    pub(super) factory: &'ctx mut SharedStrFactory,
    pub(super) assignment_tokens: &'ctx [TokenKind],
}
impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn new(
        crate_id: ast::CrateId,
        source: &'src [u8],
        file: FileId,
        context: &'ctx mut ast::GlobalContext,
        factory: &'ctx mut SharedStrFactory,
        assignment_tokens: &'ctx [TokenKind],
    ) -> ast::Result<Self> {
        Ok(Self {
            crate_id,
            context,
            tokens: tokenizer::tokens(source, file, factory)?,
            items: vec![],
            imports: vec![],
            factory,
            assignment_tokens,
        })
    }

    pub(super) fn parse_file(mut self, id: FileId) -> ast::File {
        self.parse_global_statements();
        ast::File {
            id,
            items: self.items.into(),
            imports: self.imports.into(),
        }
    }

    #[inline]
    pub(super) fn span_combine(&self, start_span: Span) -> Span {
        start_span.combine(self.token().span)
    }

    /// Skips tokens matching any of given kinds.
    pub(crate) fn skip_till(&mut self, kinds: &[TokenKind]) {
        while !self.current_is_any(kinds) && !self.current_is(&TokenKind::EndFile) {
            self.bump();
        }
    }

    /// Expects exact token kind, errors if mismatch.
    pub(crate) fn expect(&mut self, kind: &TokenKind) -> ast::Result {
        if self.current_is(kind) {
            self.bump();
            Ok(())
        } else {
            Err(self.get_expect_error(kind))
        }
    }

    /// Expects exact token kind, errors if mismatch.
    pub(crate) fn expect_any(&mut self, kinds: &[TokenKind]) -> ast::Result {
        if self.current_is_any(kinds) {
            self.bump();
            Ok(())
        } else {
            Err(self.get_expect_any_error(kinds))
        }
    }

    /// Creates error for expected single token kind.
    pub(super) fn get_expect_error(&self, expected: &TokenKind) -> ast::Fault {
        ast::Fault::new_error(
            ast::FaultKind::ExpectedExactToken {
                expected: expected.to_string().into_boxed_str(),
                found: self.token().kind.to_string().into_boxed_str(),
            },
            self.token().span,
        )
    }

    /// Creates error for expected token from set.
    pub(super) fn get_expect_any_error(&self, expected: &[TokenKind]) -> ast::Fault {
        use std::fmt::Write;
        let mut tokens_string = String::new();

        let last_index = expected.len().saturating_sub(1);
        for (i, token) in expected.iter().enumerate() {
            write!(tokens_string, "{token}").expect("should have no fmt error");
            if i != last_index {
                tokens_string.push_str("`, `");
            }
        }

        ast::Fault::new_error(
            ast::FaultKind::ExpectedOneOfTokens {
                expected: tokens_string.into_boxed_str(),
                found: self.token().kind.to_string().into_boxed_str(),
            },
            self.token().span,
        )
    }

    /// Skips all [`TokenKind::EndLine`] tokens.
    #[inline]
    pub(super) fn skip_end_lines(&mut self) {
        self.skip_while_any(&[TokenKind::EndLine])
    }

    /// Skips tokens matching any of given kinds.
    #[inline]
    pub(super) fn skip_while_any(&mut self, kinds: &[TokenKind]) {
        while self.current_is_any(kinds) && !self.current_is(&TokenKind::EndFile) {
            self.bump();
        }
    }

    /// Checks if current token matches any of given kinds.
    #[inline]
    pub(super) fn current_is_any(&self, kinds: &[TokenKind]) -> bool {
        kinds.contains(&self.token().kind)
    }

    /// Checks if current token matches exact kind.
    #[inline]
    pub(super) fn try_bump_modifier(&mut self) -> Option<TypeModifier> {
        match &self.token().kind {
            &MUT => Some(TypeModifier::Mut),
            &CONST => Some(TypeModifier::Comptime),
            _ => None,
        }
    }

    /// Checks if current token matches exact kind.
    #[inline]
    pub(super) fn current_is(&self, kind: &TokenKind) -> bool {
        &self.token().kind == kind
    }

    /// Checks if current token matches exact kind.
    #[inline]
    pub(super) fn current_is_ident(&self, string: &str) -> bool {
        match &self.token().kind {
            TokenKind::Ident(ident) => ident.as_str() == string,
            _ => false,
        }
    }

    /// Checks if current token matches exact kind.
    #[inline]
    pub(super) fn peek_is(&mut self, kind: &TokenKind) -> bool {
        &self.peek().kind == kind
    }

    /// Returns reference to current token.
    #[inline]
    pub(super) fn token(&self) -> &Token {
        self.tokens.current()
    }

    /// Advances to next token.
    #[inline]
    pub(super) fn bump(&mut self) {
        if let Err(err) = self.tokens.advance(self.factory) {
            self.log_fault(err);
        }
    }

    /// Consumes current token and advances.
    #[inline]
    pub(super) fn bump_consume(&mut self) -> Token {
        match self.tokens.consume_advance(self.factory) {
            (token, None) => token,
            (token, Some(err)) => {
                self.log_fault(err);
                token
            }
        }
    }

    /// Peeks at next token without consuming.
    #[inline]
    pub(super) fn peek(&mut self) -> Token {
        match self.tokens.peek(self.factory) {
            Ok(val) => val,
            Err(err) => {
                self.log_fault(err);
                self.token().clone()
            }
        }
    }

    /// checked if node is end of line and ends with a semicolon
    #[inline]
    pub(crate) fn ends_semicolon(&mut self) -> bool {
        self.current_is(&SEMI_COLON) && self.peek().kind == TokenKind::EndLine
    }

    pub(crate) fn try_bump_consume_ident(&mut self) -> ast::Result<Ident> {
        if !matches!(self.token().kind, TokenKind::Ident(_)) {
            return Err(ast::Fault::new_error(
                ast::FaultKind::ExpectedIdent(self.token().kind.clone()),
                self.token().span,
            ));
        }

        let token = self.bump_consume();
        let text = match token.kind {
            TokenKind::Ident(val) => val,
            _ => unreachable!(),
        };

        Ok(text)
    }

    pub(super) fn try_token_as_ident(&mut self) -> ast::Result<Ident> {
        match &self.token().kind {
            TokenKind::Ident(ident) => Ok(ident.clone()),
            TokenKind::InternalType(internal_type) => {
                let str = internal_type.as_str();
                let shared = self.factory.get_shared_str(str);
                Ok(Ident {
                    str: shared,
                    span: self.token().span,
                })
            }
            _ => Err(ast::Fault::new_error(
                ast::FaultKind::ExpectedIdent(self.token().kind.clone()),
                self.token().span,
            )),
        }
    }

    #[inline]
    pub(super) fn krate(&self) -> &ast::Crate {
        self.context
            .get_crate(self.crate_id)
            .expect("should have crate")
    }

    #[inline]
    pub(super) fn krate_mut(&mut self) -> &mut ast::Crate {
        self.context
            .get_crate_mut(self.crate_id)
            .expect("should have crate")
    }

    #[inline]
    pub(super) fn log_warning(&mut self, kind: ast::FaultKind, span: Span) {
        self.krate_mut()
            .faults
            .push(ast::Fault::new_warning(kind, span));
    }

    #[inline]
    pub(super) fn log_error(&mut self, kind: ast::FaultKind, span: Span) {
        self.krate_mut()
            .faults
            .push(ast::Fault::new_error(kind, span));
    }

    #[inline]
    pub(super) fn log_fault(&mut self, fault: impl Into<ast::Fault>) {
        self.krate_mut().faults.push(fault.into());
    }

    #[inline]
    pub(super) fn alloc_expression(&mut self, node: Expression) -> ExpressionId {
        self.krate_mut().expressions.alloc(node)
    }

    #[inline]
    pub(super) fn force_get_expression(&self, node: ExpressionId) -> &Expression {
        self.krate().expressions.force_get(node)
    }
}
