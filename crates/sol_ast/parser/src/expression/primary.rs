//! Primary expressions (GRAMMAR 5): what a unary/binary/postfix chain is built from.

use ast::{
    Asyncness, Capture, DeclarePattern, ExpressionId, ExpressionKind, FieldValue, For, ForKind,
    Form, FormatAlign, FormatCount, FormatPiece, FormatSpec, FormatTrait, GenericTypeKind, If,
    IfBranch, Lifetime, Limit, Sign, SpawnKind, TaskKind, TypeNode, TypeNodeKind, VariablePattern,
    Zeros,
};
use tokenizer::token::{
    DocKind, Ident, Literal, NumberValue, StringKind, SuffixedNumber, TokenKind, keyword::Keyword,
    symbol::Symbol,
};
use utils::{collections::array::Arr, span::Span};

use super::fits_suffix;
use crate::file::{FileParser, Parts};
use crate::skip_type;
use crate::ty::generic_arguments_type_only;
use crate::{
    AbortResult, ExpressionHost, FaultKind, HasCursor, Place, Report, attribute, binding_pattern,
    block, call_args, expect_ident, expect_symbol, expected, expression, fault_at, fault_here,
    generic_args_follow, is_discard, list, match_expression,
};

impl<'source, 'sinks> FileParser<'source, 'sinks> {
    /// One primary expression. A construct that is not supported yet is one fault, "... is not supported
    /// yet", and nothing is consumed (the recovery of the statement skips it).
    pub(crate) fn primary_expression(&mut self) -> AbortResult<ExpressionId> {
        let start = self.cursor.span();
        match self.cursor.kind().clone() {
            TokenKind::Lifetime(label) => self.labeled_expression(Lifetime::new(label)),
            TokenKind::Literal(literal) => {
                self.cursor.bump();
                if let Literal::Suffixed(SuffixedNumber {
                    value: NumberValue::Uint(value),
                    suffix,
                }) = &literal
                    && !fits_suffix(*value, *suffix, false)
                {
                    let kind = FaultKind::LiteralOutOfRange;
                    return Err(self.cursor.faults_mut().error(kind, start));
                }

                if let Literal::String(string) = &literal
                    && string.kind == StringKind::Format
                {
                    return self.format_string(string.str.len(), start);
                }

                Ok(self.alloc_kind(ExpressionKind::Literal(literal), start))
            }
            TokenKind::Keyword(keyword) => self.keyword_primary(keyword),
            TokenKind::Ident(name) => self.name_primary(name),
            TokenKind::InternalType(internal) => {
                // `int` used as a value, e.g. `int(x)`: a name like any other for now
                let name = Ident::new(self.cursor.factory_mut(), internal.as_str(), start);
                self.cursor.bump();
                let ty = TypeNodeKind::Internal(internal).at(start);
                if self.at_cast_use() {
                    return self.cast_use(ty, start);
                }
                if self.at_cast_function() {
                    return Ok(self.cast_function(ty, start));
                }
                self.name_or_call(name, start)
            }
            TokenKind::Symbol(Symbol::RoundOpen) => self.parenthesized(),
            TokenKind::Symbol(Symbol::CurlyOpen) => {
                let body = block(self)?;
                Ok(self.alloc_kind(ExpressionKind::Body(body), self.span_from(start)))
            }
            TokenKind::Symbol(Symbol::SquareOpen) if self.at_array_type_cast() => {
                self.typed_cast(start)
            }
            TokenKind::Symbol(Symbol::SquareOpen) => self.array_literal(),
            // `<&str>.(s)`: a cast to a type that does not start with a name
            TokenKind::Symbol(Symbol::Lesser) => self.angle_cast(start),
            TokenKind::Symbol(Symbol::Dot) => self.dot_literal(),
            // an attribute cannot start an expression: report it, then parse the expression after it
            TokenKind::Symbol(Symbol::Hash) => {
                let attribute = attribute(&mut self.cursor)?;
                let kind = match attribute.kind {
                    DocKind::Node => FaultKind::MisplacedAttribute,
                    DocKind::Inner => FaultKind::MisplacedInnerAttribute,
                };
                _ = fault_at(&mut self.cursor, kind, attribute.span);
                self.primary_expression()
            }
            _ => Err(expected(&mut self.cursor, "an expression")),
        }
    }

    fn keyword_primary(&mut self, keyword: Keyword) -> AbortResult<ExpressionId> {
        let span = self.cursor.span();
        match keyword {
            Keyword::True | Keyword::False => {
                self.cursor.bump();
                let literal = Literal::Bool(keyword == Keyword::True);
                Ok(self.alloc_kind(ExpressionKind::Literal(literal), span))
            }
            Keyword::Const => self.nested(|parser| parser.const_statement(span)),
            Keyword::This => {
                let name = Ident::new(self.cursor.factory_mut(), "this", span);
                self.cursor.bump();
                let binding = ExpressionKind::Binding(VariablePattern::Variable(name));
                Ok(self.alloc_kind(binding, span))
            }
            Keyword::Crate | Keyword::Extern => self.path_root(keyword),
            Keyword::Async => self.nested(|parser| parser.async_closure()),
            Keyword::Task | Keyword::Spawn => self.nested(|parser| parser.scope_block(keyword)),
            Keyword::If => self.nested(|parser| {
                let condition = parser.if_expression()?;
                Ok(parser.alloc_kind(ExpressionKind::If(condition), parser.span_from(span)))
            }),
            Keyword::For => self.nested(|parser| {
                let looping = parser.for_expression()?;
                Ok(parser.alloc_kind(ExpressionKind::For(looping), parser.span_from(span)))
            }),
            Keyword::Unsafe => self.nested(|parser| {
                parser.cursor().bump();
                let body = block(parser)?;
                Ok(parser.alloc_kind(ExpressionKind::Unsafe(body), parser.span_from(span)))
            }),
            Keyword::Match => self.nested(|parser| {
                let node = match_expression(parser)?;
                Ok(parser.alloc_kind(ExpressionKind::Match(node), parser.span_from(span)))
            }),
            _ => Err(expected(&mut self.cursor, "an expression")),
        }
    }

    /// `const` and the `if`, `for`, `match` or block it is worked out at compile time (GRAMMAR 5.13).
    fn const_statement(&mut self, span: utils::span::Span) -> AbortResult<ExpressionId> {
        self.cursor.bump();
        let inner = match *self.cursor.kind() {
            TokenKind::Keyword(keyword @ (Keyword::If | Keyword::For | Keyword::Match)) => {
                self.keyword_primary(keyword)?
            }
            TokenKind::Symbol(Symbol::CurlyOpen) => self.primary_expression()?,
            _ => return Err(expected(&mut self.cursor, "`if`, `for`, `match` or `{`")),
        };
        Ok(self.alloc_kind(ExpressionKind::Const(inner), self.span_from(span)))
    }

    /// The `crate`, `crate.this` or `extern` that starts a path (GRAMMAR 5.43): the first name of it, the rest
    /// being fields and calls as in any path. A keyword is no variable, so the two cannot be mistaken.
    fn path_root(&mut self, keyword: Keyword) -> AbortResult<ExpressionId> {
        let start = self.cursor.span();
        self.cursor.bump();
        let mut root = String::from(keyword.as_str());
        let this = self.cursor.at_symbol(Symbol::Dot)
            && self.cursor.nth(1).kind == TokenKind::Keyword(Keyword::This);
        if keyword == Keyword::Crate && this {
            self.cursor.bump();
            self.cursor.bump();
            root.push_str(".this");
        }

        let named = self.cursor.at_symbol(Symbol::Dot)
            && matches!(self.cursor.nth(1).kind, TokenKind::Ident(_));
        if !named {
            return Err(expected(&mut self.cursor, "`.` and a name"));
        }

        let span = self.span_from(start);
        let name = Ident::new(self.cursor.factory_mut(), &root, span);
        let binding = ExpressionKind::Binding(VariablePattern::Variable(name));
        Ok(self.alloc_kind(binding, span))
    }

    /// `name`, `_`, or a call `name(args)`.
    fn name_primary(&mut self, name: Ident) -> AbortResult<ExpressionId> {
        let start = self.cursor.span();
        self.cursor.bump();
        if is_discard(&name) {
            return Ok(self.alloc_kind(ExpressionKind::Binding(VariablePattern::Discard), start));
        }

        // `sol { .. }`: sol code in a gol function; `sol` is an ordinary name in sol
        if name.as_str() == "sol"
            && self.language() == ast::Language::Gol
            && self.cursor.at_symbol(Symbol::CurlyOpen)
        {
            let body = block(self)?;
            return Ok(self.alloc_kind(ExpressionKind::SolBlock(body), self.span_from(start)));
        }

        if name.as_str() == "Fn" && self.at_closure_block() {
            return self.closure(start, Asyncness::Sync, Capture::Borrow);
        }

        // `move Fn{..}`: `move` is a word of its own only in front of `Fn{`
        if name.as_str() == "move" && self.at_closure_after_name("Fn") {
            self.cursor.bump();
            return self.closure(start, Asyncness::Sync, Capture::Move);
        }

        if self.at_cast_use() || self.at_array_cast_use() {
            return self.cast_of(TypeNodeKind::Custom(name.str).at(name.span), start);
        }
        // `str` is the one type of `std` with a small name
        let names_type = name.str.starts_with(char::is_uppercase) || &*name.str == "str";
        if names_type && self.at_cast_function() {
            let ty = TypeNodeKind::Custom(name.str).at(name.span);
            return Ok(self.cast_function(ty, start));
        }

        if self.at_view_cast() {
            self.cursor.bump_symbol(Symbol::And);
            let inner = Box::new(TypeNodeKind::Custom(name.str).at(name.span));
            let ty = TypeNodeKind::View {
                inner,
                lifetimes: Arr::new(),
            };
            let ty = ty.at(self.span_from(name.span));
            return self.cast_of(ty, start);
        }

        // `Token&.make()`: said, and read as if the `&` were not there
        if self.at_marked_name(&name) {
            let span = self.cursor.span();
            let _ = self
                .cursor
                .faults_mut()
                .error(FaultKind::ViewMarkerOnName, span);
            self.cursor.bump_symbol(Symbol::And);
        }

        self.name_or_call(name, start)
    }

    /// After `Fn`: a `{` that touches it. `Fn` is a keyword only in front of a brace (GRAMMAR 5.10).
    fn at_closure_block(&mut self) -> bool {
        self.cursor.at_symbol(Symbol::CurlyOpen) && self.cursor.touches_prev()
    }

    /// `Fn{ [params =>] body }`, after the `Fn`.
    fn closure(
        &mut self,
        start: utils::span::Span,
        asyncness: Asyncness,
        capture: Capture,
    ) -> AbortResult<ExpressionId> {
        let crate::ClosureParts { weak, params, body } = self.closure_block()?;
        let params = params.map(Arr::from_vec);
        let kind = ExpressionKind::Closure {
            weak: Arr::from_vec(weak),
            params,
            body,
            asyncness,
            capture,
        };
        Ok(self.alloc_kind(kind, self.span_from(start)))
    }

    /// The current token is the name `name` and a touching `{` follows it.
    fn at_closure_after_name(&mut self, name: &str) -> bool {
        let at_name =
            matches!(self.cursor.kind(), TokenKind::Ident(ident) if ident.as_str() == name);
        at_name
            && {
                let open = self.cursor.nth(1);
                open.kind == TokenKind::Symbol(Symbol::CurlyOpen)
            }
            && {
                let name_end = self.cursor.span().end;
                self.cursor.nth(1).span.start == name_end
            }
    }

    /// `async [move] Fn{..}`, at the `async`.
    #[inline(never)]
    fn async_closure(&mut self) -> AbortResult<ExpressionId> {
        let start = self.cursor.span();
        self.cursor.bump_keyword(Keyword::Async);
        let mut capture = Capture::Borrow;
        if matches!(self.cursor.kind(), TokenKind::Ident(ident) if ident.as_str() == "move") {
            self.cursor.bump();
            capture = Capture::Move;
        }

        if !self.at_closure_after_name("Fn") {
            return Err(expected(&mut self.cursor, "`Fn{` after `async`"));
        }

        self.cursor.bump();
        self.closure(start, Asyncness::Async, capture)
    }

    /// `task { }`, `task.blocking { }`, `spawn { }`, `spawn.parallel { }`, at the keyword.
    #[inline(never)]
    fn scope_block(&mut self, keyword: Keyword) -> AbortResult<ExpressionId> {
        let start = self.cursor.span();
        self.cursor.bump_keyword(keyword);
        let word = if keyword == Keyword::Task {
            "blocking"
        } else {
            "parallel"
        };

        let mut flagged = false;
        if self.cursor.eat_symbol(Symbol::Dot) {
            match self.cursor.kind().clone() {
                TokenKind::Ident(name) if name.as_str() == word => {
                    self.cursor.bump();
                    flagged = true;
                }
                _ => return Err(expected(&mut self.cursor, word)),
            }
        }

        let body = block(self)?;
        let kind = if keyword == Keyword::Task {
            ExpressionKind::Task {
                kind: if flagged {
                    TaskKind::Blocking
                } else {
                    TaskKind::Scoped
                },
                body,
            }
        } else {
            ExpressionKind::Spawn {
                kind: if flagged {
                    SpawnKind::Parallel
                } else {
                    SpawnKind::Concurrent
                },
                body,
            }
        };
        Ok(self.alloc_kind(kind, self.span_from(start)))
    }

    /// After a name: `&.(` or `&.[`, all touching: a cast to a view type, `Token&.()`.
    fn at_view_cast(&mut self) -> bool {
        let cursor = &mut self.cursor;
        if !cursor.at_symbol(Symbol::And) || !cursor.touches_prev() {
            return false;
        }

        cursor.nth(1).kind == TokenKind::Symbol(Symbol::Dot)
            && cursor.touches_nth(0, 1)
            && matches!(
                cursor.nth(2).kind,
                TokenKind::Symbol(Symbol::RoundOpen | Symbol::SquareOpen)
            )
            && cursor.touches_nth(1, 2)
    }

    /// After the name of a type: `&.method`, all touching, a view's name with its `&`. A variant starts with
    /// a capital and a method does not, so `flags&.Read` is still the operator.
    fn at_marked_name(&mut self, name: &Ident) -> bool {
        let cursor = &mut self.cursor;
        if !name.as_str().starts_with(|it: char| it.is_uppercase())
            || !cursor.at_symbol(Symbol::And)
            || !cursor.touches_prev()
        {
            return false;
        }

        cursor.nth(1).kind == TokenKind::Symbol(Symbol::Dot)
            && cursor.touches_nth(0, 1)
            && matches!(&cursor.nth(2).kind, TokenKind::Ident(method)
                if method.as_str().starts_with(|it: char| it.is_lowercase()))
            && cursor.touches_nth(1, 2)
    }

    /// The name was just consumed.
    fn name_or_call(&mut self, name: Ident, start: utils::span::Span) -> AbortResult<ExpressionId> {
        let cursor = &mut self.cursor;
        if cursor.endline_before() {
            return Ok(self.alloc_kind(binding(name), start));
        }

        let mut generics = Arr::new();
        if cursor.at_symbol(Symbol::Lesser) && generic_args_follow(cursor) {
            generics = generic_arguments_type_only(self)?;
            if self.at_cast_use() || self.at_array_cast_use() {
                let ty = TypeNodeKind::Generic {
                    name: name.str,
                    args: generics.into_iter().map(GenericTypeKind::Type).collect(),
                };
                let ty = ty.at(self.span_from(name.span));
                return self.cast_of(ty, start);
            }

            self.expect_call()?;
        }

        let cursor = &mut self.cursor;
        if !cursor.at_symbol(Symbol::RoundOpen) {
            return Ok(self.alloc_kind(binding(name), start));
        }

        let args = call_args(self)?;
        let kind = ExpressionKind::Call {
            name,
            generics,
            args,
            callee: None,
        };
        Ok(self.alloc_kind(kind, self.span_from(start)))
    }

    /// After type arguments in expression position: only `(` (a call) may follow.
    fn expect_call(&mut self) -> AbortResult<()> {
        let cursor = &mut self.cursor;
        if cursor.at_symbol(Symbol::Dot) {
            let what = "a static member of a generic type";
            return Err(fault_here(cursor, FaultKind::Unsupported(what.into())));
        }

        if !cursor.at_symbol(Symbol::RoundOpen) {
            return Err(expected(cursor, "`(`"));
        }

        Ok(())
    }

    /// `'name: for ...` or `'name: { ... }`
    fn labeled_expression(&mut self, label: Lifetime) -> AbortResult<ExpressionId> {
        // the label is the start of the expression
        let start = self.cursor.bump().span;
        const FOR: TokenKind = TokenKind::Keyword(Keyword::For);

        expect_symbol(&mut self.cursor, Symbol::Colon)?;

        if self.cursor.at(&FOR) {
            let mut looper = self.for_expression()?;
            looper.label = Some(label);
            return Ok(self.alloc_kind(ExpressionKind::For(looper), self.span_from(start)));
        }

        if self.cursor.at_symbol(Symbol::CurlyOpen) {
            let body = block(self)?;
            return Ok(self.alloc_kind(
                ExpressionKind::Labeled { label, body },
                self.span_from(start),
            ));
        }

        Err(fault_here(
            &mut self.cursor,
            FaultKind::LabelInInvalidContext,
        ))
    }

    /// After a type name: `.(` with nothing between them, as in `int.('a')`. A `.(` anywhere else is a tuple
    /// literal, which cannot follow an operand.
    fn at_cast_use(&mut self) -> bool {
        let cursor = &mut self.cursor;
        if !cursor.at_symbol(Symbol::Dot) || !cursor.touches_prev() {
            return false;
        }

        let dot = cursor.token().clone();
        let next = cursor.nth(1);
        next.kind == TokenKind::Symbol(Symbol::RoundOpen) && next.touches(&dot)
    }

    /// At the `.` after a type: whether `.[` follows, touching (an array cast, GRAMMAR 2.4).
    fn at_array_cast_use(&mut self) -> bool {
        let cursor = &mut self.cursor;
        if !cursor.at_symbol(Symbol::Dot) || !cursor.touches_prev() {
            return false;
        }

        let dot = cursor.token().clone();
        let next = cursor.nth(1);
        next.kind == TokenKind::Symbol(Symbol::SquareOpen) && next.touches(&dot)
    }

    /// At a `[`: a type in front of a cast, `[dyn]f64.()` or `[&]u8.[1, 2]`. Looks past the type, so a plain
    /// array literal never matches.
    #[inline(never)]
    fn at_array_type_cast(&mut self) -> bool {
        let Some(end) = skip_type(&mut self.cursor, 0) else {
            return false;
        };

        let dot = self.cursor.nth(end).clone();
        let next = self.cursor.nth(end + 1).clone();
        dot.kind == TokenKind::Symbol(Symbol::Dot)
            && matches!(
                next.kind,
                TokenKind::Symbol(Symbol::RoundOpen | Symbol::SquareOpen)
            )
            && next.touches(&dot)
    }

    /// `<type>.(value)`, at the `<`.
    #[inline(never)]
    fn angle_cast(&mut self, start: utils::span::Span) -> AbortResult<ExpressionId> {
        self.cursor.bump();
        let ty = crate::ty(self)?;
        crate::expect_symbol(&mut self.cursor, Symbol::Greater)?;
        self.cast_of(ty, start)
    }

    /// The type of a cast, then its `.( )` or `.[ ]`. The cursor is on the type.
    #[inline(never)]
    fn typed_cast(&mut self, start: utils::span::Span) -> AbortResult<ExpressionId> {
        let ty = crate::ty(self)?;
        self.cast_of(ty, start)
    }

    /// At the `.` after the type of a cast: `.( [value] )` or `.[ items ]`.
    #[inline(never)]
    fn cast_of(&mut self, ty: TypeNode, start: utils::span::Span) -> AbortResult<ExpressionId> {
        if self.at_array_cast_use() {
            self.cursor.bump_symbol(Symbol::Dot);
            if self.cursor.nth(1).kind == TokenKind::Keyword(Keyword::For) {
                let generator = self.bracketed_generator()?;
                let kind = ExpressionKind::GeneratorCast { ty, generator };
                return Ok(self.alloc_kind(kind, self.span_from(start)));
            }

            let items = self.expression_list(Symbol::SquareOpen, Symbol::SquareClose)?;
            let kind = ExpressionKind::ArrayCast {
                ty,
                items: Arr::from_vec(items),
            };
            return Ok(self.alloc_kind(kind, self.span_from(start)));
        }

        if self.at_cast_use() {
            return self.cast_use(ty, start);
        }

        Err(expected(
            &mut self.cursor,
            "`.(` or `.[` after the type of a cast",
        ))
    }

    /// At the `.` after a type: whether nothing follows it that it could be the start of, `apply(int.)`.
    fn at_cast_function(&mut self) -> bool {
        let cursor = &mut self.cursor;
        cursor.at_symbol(Symbol::Dot)
            && cursor.touches_prev()
            && matches!(
                cursor.nth(1).kind,
                TokenKind::Symbol(
                    Symbol::RoundClose | Symbol::Comma | Symbol::CurlyClose | Symbol::SquareClose
                )
            )
    }

    fn cast_function(&mut self, ty: TypeNode, start: utils::span::Span) -> ExpressionId {
        self.cursor.bump_symbol(Symbol::Dot);
        self.alloc_kind(ExpressionKind::CastFunction(ty), self.span_from(start))
    }

    /// `.( [value] )` after the type name: converts `value` into the type, or makes its default value.
    fn cast_use(&mut self, ty: TypeNode, start: utils::span::Span) -> AbortResult<ExpressionId> {
        self.cursor.bump_symbol(Symbol::Dot);
        self.cursor.bump_symbol(Symbol::RoundOpen);
        let value = if self.cursor.eat_symbol(Symbol::RoundClose) {
            None
        } else {
            let value = self.with_place(Place::Body, expression)?;
            if self.cursor.at_symbol(Symbol::Comma) {
                return Err(fault_here(&mut self.cursor, FaultKind::CastValueCount));
            }

            crate::expect_symbol(&mut self.cursor, Symbol::RoundClose)?;
            Some(value)
        };

        let kind = ExpressionKind::Cast { ty, value };
        Ok(self.alloc_kind(kind, self.span_from(start)))
    }

    /// `[a, b, c]`, at the `[`.
    fn array_literal(&mut self) -> AbortResult<ExpressionId> {
        let start = self.cursor.span();
        if self.cursor.nth(1).kind == TokenKind::Keyword(Keyword::For) {
            let generator = self.bracketed_generator()?;
            let kind = ExpressionKind::Generator(generator);
            return Ok(self.alloc_kind(kind, self.span_from(start)));
        }

        let items = self.expression_list(Symbol::SquareOpen, Symbol::SquareClose)?;
        Ok(self.alloc_kind(
            ExpressionKind::Array(Arr::from_vec(items)),
            self.span_from(start),
        ))
    }

    /// `[for [i,] el in xs => body]` or `[for xs]`, at the `[`.
    #[inline(never)]
    fn bracketed_generator(&mut self) -> AbortResult<ast::Generator> {
        self.cursor.bump_symbol(Symbol::SquareOpen);
        self.cursor.bump_keyword(Keyword::For);
        let generator = if self.foreach_head_follows() {
            let (index, element, collection) = self.foreach_head()?;

            crate::expect_symbol(&mut self.cursor, Symbol::Arrow)?;
            let body = self.with_place(Place::Body, expression)?;
            ast::Generator {
                index,
                element: Some(element),
                source: collection,
                body: Some(body),
            }
        } else {
            let source = self.with_place(Place::Body, expression)?;
            if self.cursor.at_symbol(Symbol::Arrow) {
                return Err(fault_here(&mut self.cursor, FaultKind::MissingForPattern));
            }

            ast::Generator {
                index: None,
                element: None,
                source,
                body: None,
            }
        };

        crate::expect_symbol(&mut self.cursor, Symbol::SquareClose)?;
        Ok(generator)
    }

    /// `.Circle(3)` or `.Empty`, at the `.`: a variant of the expected type (GRAMMAR 5.8).
    fn dot_literal(&mut self) -> AbortResult<ExpressionId> {
        let start = self.cursor.bump().span;
        let kind = if let TokenKind::Ident(name) = self.cursor.kind().clone()
            && name.starts_with_capital()
        {
            // `.Circle(3)`, `.Empty`: a variant of the expected type (GRAMMAR 5.8)
            self.cursor.bump();
            let args = if self.cursor.at_symbol(Symbol::RoundOpen) && !self.cursor.endline_before()
            {
                Some(call_args(self)?)
            } else {
                None
            };
            ExpressionKind::Variant { name, args }
        } else {
            return Err(expected(&mut self.cursor, "a variant name after `.`"));
        };

        Ok(self.alloc_kind(kind, self.span_from(start)))
    }

    /// `open expression, expression, ... close`
    fn expression_list(&mut self, open: Symbol, close: Symbol) -> AbortResult<Vec<ExpressionId>> {
        self.with_place(Place::Body, |parser| list(parser, open, close, expression))
    }

    /// `()`, `(expression)`, a tuple `(a, b)` / `(a,)` or a named tuple `(id: 1, name:)`, at the `(`.
    /// The items are a bracket list: a newline before the `)` needs a trailing comma and a bad item is
    /// skipped on its own.
    /// The `f".."` at `span`, whose body is `length` bytes: each `{..}` is read as an expression of its own.
    fn format_string(&mut self, length: usize, span: Span) -> AbortResult<ExpressionId> {
        let pieces = self.cursor.format_pieces(span, length);
        let mut parts = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let part = match piece {
                tokenizer::FormatPiece::Text(text) => {
                    let text = self.cursor.factory_mut().get_shared_str(&text);
                    FormatPiece::Text(text)
                }
                tokenizer::FormatPiece::Hole(hole) => FormatPiece::Value {
                    value: self.hole(&hole)?,
                    spec: match &hole.spec {
                        Some(spec) => Some(Box::new(self.format_spec(spec, &hole, span)?)),
                        None => None,
                    },
                },
                tokenizer::FormatPiece::Stray(at) => {
                    let kind = FaultKind::ExpectedExactToken {
                        expected: "}}".into(),
                        found: "}".into(),
                    };
                    return Err(fault_at(&mut self.cursor, kind, at));
                }
            };
            parts.push(part);
        }
        let kind = ExpressionKind::Format(Arr::from_vec(parts));
        Ok(self.alloc_kind(kind, span))
    }

    /// The `spec` of `hole`, in the f-string at `span`: `[[fill]align][sign]['#']['0'][width]['.' precision][type]`.
    fn format_spec(
        &mut self,
        spec: &str,
        hole: &tokenizer::Hole,
        span: Span,
    ) -> AbortResult<FormatSpec> {
        let mut read = SpecReader {
            rest: spec,
            holes: hole.spec_holes.iter(),
        };
        let mut parsed = FormatSpec::default();
        let mut chars = read.rest.chars();
        let (first, second) = (chars.next(), chars.next());
        if let (Some(fill), Some(align)) = (first, second.and_then(alignment)) {
            (parsed.fill, parsed.align) = (Some(fill), Some(align));
            read.rest = &read.rest[fill.len_utf8() + 1..];
        } else if let Some(align) = first.and_then(alignment) {
            parsed.align = Some(align);
            read.rest = &read.rest[1..];
        }
        if read.eat('+') {
            parsed.sign = Sign::Always;
        }
        if read.eat('#') {
            parsed.form = Form::Alternate;
        }
        if read.eat('0') {
            parsed.zeros = Zeros::Pad;
        }
        parsed.width = self.format_count(&mut read)?;
        let mut missing = false;
        if read.eat('.') {
            parsed.precision = self.format_count(&mut read)?;
            missing = parsed.precision.is_none();
        }
        let trait_of = match read.rest {
            "" => Some(FormatTrait::Display),
            "?" => Some(FormatTrait::Debug),
            "x" => Some(FormatTrait::LowerHex),
            "X" => Some(FormatTrait::UpperHex),
            "o" => Some(FormatTrait::Octal),
            "b" => Some(FormatTrait::Binary),
            "e" => Some(FormatTrait::LowerExp),
            "E" => Some(FormatTrait::UpperExp),
            _ => None,
        };
        match trait_of {
            Some(trait_of) if !missing => {
                parsed.trait_of = trait_of;
                Ok(parsed)
            }
            _ => {
                let kind = FaultKind::UnsupportedFormat { spec: spec.into() };
                Err(fault_at(&mut self.cursor, kind, span))
            }
        }
    }

    /// The number or `{expression}` that a spec goes on with, if it does.
    fn format_count(&mut self, read: &mut SpecReader<'_>) -> AbortResult<Option<FormatCount>> {
        if read.rest.starts_with('{') {
            let Some(hole) = read.holes.next() else {
                return Ok(None);
            };
            let value = self.hole(hole)?;
            // the braces of the hole, with what nests in it
            let mut depth = 0;
            let end = read.rest.char_indices().find(|&(_, ch)| {
                depth += i32::from(ch == '{') - i32::from(ch == '}');
                depth == 0
            });
            let Some((end, _)) = end else {
                return Ok(None);
            };
            read.rest = &read.rest[end + 1..];
            return Ok(Some(FormatCount::Value(value)));
        }
        let digits = read.rest.len()
            - read
                .rest
                .trim_start_matches(|ch: char| ch.is_ascii_digit())
                .len();
        let number = read.rest[..digits].parse().ok();
        if number.is_some() {
            read.rest = &read.rest[digits..];
        }
        Ok(number.map(FormatCount::Number))
    }

    /// The expression in a `{..}`, read by a parser of its own that shares the arenas.
    fn hole(&mut self, hole: &tokenizer::Hole) -> AbortResult<ExpressionId> {
        let language = self.language();
        let mut inner = FileParser::new(
            self.cursor.hole(hole),
            self.depth,
            language,
            Parts {
                expressions: self.expressions,
                statements: self.statements,
                functions: self.functions,
                bodies: self.bodies,
            },
        );
        let value = expression(&mut inner)?;
        if inner.cursor.kind() != &TokenKind::EndFile {
            return Err(expected(&mut inner.cursor, "}"));
        }
        Ok(value)
    }

    fn parenthesized(&mut self) -> AbortResult<ExpressionId> {
        let start = self.cursor.span();
        if self.cursor.nth(1).kind == TokenKind::Symbol(Symbol::RoundClose) {
            self.cursor.bump();
            self.cursor.bump();
            return Ok(self.alloc_kind(ExpressionKind::None, self.span_from(start)));
        }

        if self.at_named_tuple_field() {
            let fields = self.with_place(Place::Body, |parser| {
                list(
                    parser,
                    Symbol::RoundOpen,
                    Symbol::RoundClose,
                    named_tuple_field,
                )
            })?;
            let kind = ExpressionKind::NamedTuple(Arr::from_vec(fields));
            return Ok(self.alloc_kind(kind, self.span_from(start)));
        }

        let mut comma = false;
        let mut items = self.with_place(Place::Body, |parser| {
            list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
                let item = expression(parser)?;
                comma |= parser.cursor().at_symbol(Symbol::Comma);
                Ok(item)
            })
        })?;

        // `(a)` is grouping; a comma makes it a tuple, `(a,)` included
        if let (false, 1) = (comma, items.len()) {
            return Ok(items.remove(0));
        }

        let kind = ExpressionKind::Tuple(Arr::from_vec(items));
        Ok(self.alloc_kind(kind, self.span_from(start)))
    }

    /// An `IDENT :` after the `(` at the cursor: the first field of a named tuple (the token `:`, not `:=`).
    fn at_named_tuple_field(&mut self) -> bool {
        matches!(self.cursor.nth(1).kind, TokenKind::Ident(_))
            && self.cursor.nth(2).kind == TokenKind::Symbol(Symbol::Colon)
    }

    /// `if condition block [else (if | block)]`, at the `if`.
    fn if_expression(&mut self) -> AbortResult<If> {
        self.cursor.bump_keyword(Keyword::If);
        let condition = self.with_place(Place::Head, expression)?;
        let then = block(self)?;

        let branch = if self.cursor.eat(&TokenKind::Keyword(Keyword::Else)) {
            if self.cursor.at(&TokenKind::Keyword(Keyword::If)) {
                Some(IfBranch::If(Box::new(
                    self.nested(|parser| parser.if_expression())?,
                )))
            } else {
                Some(IfBranch::Else(block(self)?))
            }
        } else {
            None
        };

        Ok(If {
            condition,
            then,
            branch,
        })
    }

    /// `for [head] [limit expression] block`, at the `for`.
    fn for_expression(&mut self) -> AbortResult<For> {
        self.cursor.bump_keyword(Keyword::For);

        let kind = if self.at_endless_loop_head() {
            ForKind::Loop
        } else if self.foreach_head_follows() {
            let (index, element, collection) = self.foreach_head()?;
            ForKind::Foreach {
                index,
                element,
                collection,
            }
        } else {
            ForKind::While(self.with_place(Place::Head, expression)?)
        };

        let rounds = if self.cursor.eat(&TokenKind::Keyword(Keyword::Limit)) {
            Some(self.with_place(Place::Head, expression)?)
        } else {
            None
        };

        let body = block(self)?;
        let has_else = self.cursor.at(&TokenKind::Keyword(Keyword::Else));
        // either fault leaves the rest of the loop as it is written
        match (rounds, has_else) {
            (Some(_), false) => {
                let _ = fault_here(&mut self.cursor, FaultKind::LimitWithoutElse);
            }
            (None, true) => {
                let _ = fault_here(&mut self.cursor, FaultKind::ElseWithoutLimit);
            }
            _ => (),
        }
        let otherwise = if self.cursor.eat(&TokenKind::Keyword(Keyword::Else)) {
            Some(block(self)?)
        } else {
            None
        };
        let limit = rounds
            .zip(otherwise)
            .map(|(rounds, otherwise)| Limit { rounds, otherwise });
        Ok(For {
            label: None,
            kind,
            body,
            limit,
        })
    }

    /// `for {` and `for limit` have no head, unless that `{ ... }` is itself the head: `for { x } limit 5 { }`
    /// (a block followed by `limit` or by the body).
    fn at_endless_loop_head(&mut self) -> bool {
        let cursor = &mut self.cursor;
        if cursor.at(&TokenKind::Keyword(Keyword::Limit)) {
            return true;
        }

        if !cursor.at_symbol(Symbol::CurlyOpen) {
            return false;
        }

        let Some(close) = cursor.matching_close() else {
            return true;
        };

        let after = cursor.nth(close + 1);
        !(matches!(after.kind, TokenKind::Keyword(Keyword::Limit))
            || matches!(after.kind, TokenKind::Symbol(Symbol::CurlyOpen)))
    }

    /// `pattern in`, `pattern, pattern in`: decided by lookahead, so a `while` condition is never half parsed
    /// as a pattern.
    fn foreach_head_follows(&mut self) -> bool {
        let cursor = &mut self.cursor;
        let mut index = 0;
        if matches!(
            cursor.nth(index).kind,
            TokenKind::Keyword(Keyword::Mut | Keyword::Const)
        ) {
            index += 1;
        }

        let first = cursor.nth(index).kind.clone();
        let after = match first {
            // `Wrapper(inner)` and `Run{result, ..}`: skip the brackets after the name
            TokenKind::Ident(_)
                if matches!(
                    cursor.nth(index + 1).kind,
                    TokenKind::Symbol(Symbol::RoundOpen | Symbol::CurlyOpen)
                ) =>
            {
                match cursor.matching_close_from(index + 1) {
                    Some(close) => close + 1,
                    None => return false,
                }
            }
            TokenKind::Ident(_) => index + 1,
            // `(a, b)` and `{id, name: n}`
            TokenKind::Symbol(Symbol::RoundOpen | Symbol::CurlyOpen) => {
                match cursor.matching_close_from(index) {
                    Some(close) => close + 1,
                    None => return false,
                }
            }
            _ => return false,
        };

        match cursor.nth(after).kind {
            TokenKind::Keyword(Keyword::In) => true,
            // `i, el in`: the comma form
            TokenKind::Symbol(Symbol::Comma) => true,
            _ => false,
        }
    }

    fn foreach_head(
        &mut self,
    ) -> AbortResult<(Option<DeclarePattern>, DeclarePattern, ExpressionId)> {
        let first: DeclarePattern = binding_pattern(self)?;
        let (index, element) = if self.cursor.eat_symbol(Symbol::Comma) {
            (Some(first), binding_pattern(self)?)
        } else {
            (None, first)
        };

        if !self.cursor.eat(&TokenKind::Keyword(Keyword::In)) {
            return Err(expected(&mut self.cursor, "`in`"));
        }

        let collection = self.with_place(Place::Head, expression)?;
        Ok((index, element, collection))
    }
}

fn binding(name: Ident) -> ExpressionKind {
    ExpressionKind::Binding(VariablePattern::Variable(name))
}

/// One field of a named tuple: `name: value` or `name:`.
fn named_tuple_field<'source, 'sinks, P>(parser: &mut P) -> AbortResult<FieldValue>
where
    P: ExpressionHost<'source, 'sinks>,
{
    let name = expect_ident(parser.cursor())?;
    crate::expect_symbol(parser.cursor(), Symbol::Colon)?;
    let at_end =
        parser.cursor().at_symbol(Symbol::Comma) || parser.cursor().at_symbol(Symbol::RoundClose);
    let value = if at_end {
        None
    } else {
        Some(expression(parser)?)
    };

    Ok(FieldValue { name, value })
}

/// What is left of a format spec, and the `{..}` that are still to come in it.
struct SpecReader<'a> {
    rest: &'a str,
    holes: std::slice::Iter<'a, tokenizer::Hole>,
}

impl SpecReader<'_> {
    fn eat(&mut self, expected: char) -> bool {
        match self.rest.strip_prefix(expected) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }
}

fn alignment(ch: char) -> Option<FormatAlign> {
    match ch {
        '<' => Some(FormatAlign::Left),
        '^' => Some(FormatAlign::Center),
        '>' => Some(FormatAlign::Right),
        _ => None,
    }
}
