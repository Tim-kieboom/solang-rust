//! Primary expressions (GRAMMAR 5): what a unary/binary/postfix chain is built from.

use ast::{
    DeclarePattern, ExpressionId, ExpressionKind, FaultKind, FieldValue, For, ForKind,
    GenericTypeKind, If, IfBranch, Lifetime, StructLiteral, TypeNode, VariablePattern,
};
use tokenizer::token::{
    DocKind, Ident, Literal, NumberValue, SuffixedNumber, TokenKind, keyword::Keyword, symbol::Symbol,
};
use utils::collections::array::Arr;

use crate::file::FileParser;
use super::fits_suffix;
use crate::ty::generic_arguments_type_only;
use crate::{
    AbortResult, ExpressionHost, HasCursor, Report, StructLiterals, attribute, binding_pattern, block,
    call_args, expect_ident, expect_symbol, expected, expression, fault_at, fault_here,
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
                    let kind = FaultKind::IntegerOutOfRange;
                    return Err(self.cursor.faults_mut().error(kind, start));
                }

                Ok(self.alloc_kind(ExpressionKind::Literal(literal), start))
            }
            TokenKind::Keyword(keyword) => self.keyword_primary(keyword),
            TokenKind::Ident(name) => self.name_primary(name),
            TokenKind::InternalType(internal) => {
                // `int` used as a value, e.g. `int(x)`: a name like any other for now
                let name = Ident::new(self.cursor.factory_mut(), internal.as_str(), start);
                self.cursor.bump();
                if self.at_cast_use() {
                    return self.cast_use(TypeNode::Internal(internal), start);
                }
                self.name_or_call(name, start)
            }
            TokenKind::Symbol(Symbol::RoundOpen) => self.parenthesized(),
            TokenKind::Symbol(Symbol::CurlyOpen) => {
                let body = block(self)?;
                Ok(self.alloc_kind(ExpressionKind::Body(body), self.span_from(start)))
            }
            TokenKind::Symbol(Symbol::SquareOpen) => self.array_literal(),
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
            Keyword::This => {
                let name = Ident::new(self.cursor.factory_mut(), "this", span);
                self.cursor.bump();
                let binding = ExpressionKind::Binding(VariablePattern::Variable(name));
                Ok(self.alloc_kind(binding, span))
            }
            Keyword::If => self.nested(|parser| {
                let condition = parser.if_expression()?;
                Ok(parser.alloc_kind(ExpressionKind::If(condition), parser.span_from(span)))
            }),
            Keyword::For => self.nested(|parser| {
                let looping = parser.for_expression()?;
                Ok(parser.alloc_kind(ExpressionKind::For(looping), parser.span_from(span)))
            }),
            Keyword::Match => self.nested(|parser| {
                let node = match_expression(parser)?;
                Ok(parser.alloc_kind(ExpressionKind::Match(node), parser.span_from(span)))
            }),
            _ => Err(expected(&mut self.cursor, "an expression")),
        }
    }

    /// `name`, `_`, or a call `name(args)`.
    fn name_primary(&mut self, name: Ident) -> AbortResult<ExpressionId> {
        let start = self.cursor.span();
        self.cursor.bump();
        if is_discard(&name) {
            return Ok(self.alloc_kind(ExpressionKind::Binding(VariablePattern::Discard), start));
        }

        if self.at_cast_use() {
            return self.cast_use(TypeNode::Custom(name.str), start);
        }

        self.name_or_call(name, start)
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
            if self.at_cast_use() {
                let ty = TypeNode::Generic {
                    name: name.str,
                    args: generics.into_iter().map(GenericTypeKind::Type).collect(),
                };
                return self.cast_use(ty, start);
            }

            self.expect_call_or_literal()?;
        }

        let literals_allowed = self.struct_literals_allowed() || !generics.is_empty();
        let cursor = &mut self.cursor;
        if cursor.at_symbol(Symbol::CurlyOpen) && literals_allowed {
            return self.struct_literal(name, generics, start);
        }

        if cursor.at_symbol(Symbol::CurlyOpen) && self.struct_literal_then_body() {
            // `if a == Data{x} { ... }`: the fields are followed by the real body. Say what is wrong and
            // parse the literal anyway, so the rest of the statement is not lost.
            let _ = fault_here(&mut self.cursor, FaultKind::StructLiteralInHead);
            return self.struct_literal(name, generics, start);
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

    /// After type arguments in expression position: only `(` (a call) or `{` (a struct literal) may follow.
    fn expect_call_or_literal(&mut self) -> AbortResult<()> {
        let cursor = &mut self.cursor;
        if cursor.at_symbol(Symbol::Dot) {
            let what = "a static member of a generic type";
            return Err(fault_here(cursor, FaultKind::Unsupported(what.into())));
        }

        if !cursor.at_symbol(Symbol::RoundOpen) && !cursor.at_symbol(Symbol::CurlyOpen) {
            return Err(expected(cursor, "`(` or `{`"));
        }

        Ok(())
    }

    /// `'name: for ...` or `'name: { ... }`
    fn labeled_expression(&mut self, label: Lifetime) -> AbortResult<ExpressionId> {
        self.cursor.bump();
        const FOR: TokenKind = TokenKind::Keyword(Keyword::For);

        let start = self.cursor.span();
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

    /// In a head, where `name {` is normally the body: whether this `{ ... }` is directly followed by another
    /// `{`, which makes the first one a struct literal that needed parentheses.
    fn struct_literal_then_body(&mut self) -> bool {
        let cursor = &mut self.cursor;
        let Some(close) = cursor.matching_close() else {
            return false;
        };

        cursor.nth(close + 1).kind == TokenKind::Symbol(Symbol::CurlyOpen)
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

    /// `.( [value] )` after the type name: converts `value` into the type, or makes its default value.
    fn cast_use(&mut self, ty: TypeNode, start: utils::span::Span) -> AbortResult<ExpressionId> {
        self.cursor.bump(); // `.`
        self.cursor.bump(); // `(`
        let value = if self.cursor.eat_symbol(Symbol::RoundClose) {
            None
        } else {
            let value = self.with_struct_literals(StructLiterals::Allowed, expression)?;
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
        let items = self.expression_list(Symbol::SquareOpen, Symbol::SquareClose)?;
        Ok(self.alloc_kind(
            ExpressionKind::Array(Arr::from_vec(items)),
            self.span_from(start),
        ))
    }

    /// `.(a, b)` or `.{name: a, other: b}`, at the `.`. A `.` that starts an expression can only be one of
    /// these two.
    fn dot_literal(&mut self) -> AbortResult<ExpressionId> {
        let start = self.cursor.bump().span;
        let kind = if self.cursor.at_symbol(Symbol::RoundOpen) {
            if self.cursor.nth(1).kind == TokenKind::Symbol(Symbol::RoundClose) {
                return Err(fault_here(&mut self.cursor, FaultKind::EmptyTupleLiteral));
            }

            let items = self.expression_list(Symbol::RoundOpen, Symbol::RoundClose)?;
            ExpressionKind::Tuple(Arr::from_vec(items))
        } else if self.cursor.at_symbol(Symbol::CurlyOpen) {
            if self.cursor.nth(1).kind == TokenKind::Symbol(Symbol::CurlyClose) {
                let kind = FaultKind::EmptyNamedTupleLiteral;
                return Err(fault_here(&mut self.cursor, kind));
            }

            let fields = self.field_values(true)?;
            ExpressionKind::NamedTuple(Arr::from_vec(fields.values))
        } else {
            return Err(expected(&mut self.cursor, "`(` or `{` after `.`"));
        };

        Ok(self.alloc_kind(kind, self.span_from(start)))
    }

    /// `Name{field, field: value, ..}`, at the `{` after the name.
    fn struct_literal(
        &mut self,
        name: Ident,
        generics: Arr<TypeNode>,
        start: utils::span::Span,
    ) -> AbortResult<ExpressionId> {
        let fields = self.field_values(false)?;
        let literal = StructLiteral {
            name,
            generics,
            fields: Arr::from_vec(fields.values),
            rest: fields.rest,
        };
        Ok(self.alloc_kind(ExpressionKind::Struct(literal), self.span_from(start)))
    }

    /// `open expression, expression, ... close`
    fn expression_list(&mut self, open: Symbol, close: Symbol) -> AbortResult<Vec<ExpressionId>> {
        self.with_struct_literals(StructLiterals::Allowed, |parser| {
            list(parser, open, close, expression)
        })
    }

    /// The `{ ... }` of a struct literal (`named` is false: `name` alone is allowed, `..` ends the list) or of
    /// a named tuple (`named` is true: every entry is `name: value`).
    fn field_values(&mut self, named: bool) -> AbortResult<FieldValues> {
        let mut rest = false;
        let values = self.with_struct_literals(StructLiterals::Allowed, |parser| {
            list(parser, Symbol::CurlyOpen, Symbol::CurlyClose, |parser| {
                if rest {
                    return Err(fault_here(&mut parser.cursor, FaultKind::RestNotLast));
                }

                if !named && parser.cursor.eat_symbol(Symbol::Range) {
                    rest = true;
                    return Ok(None);
                }

                let name = expect_ident(&mut parser.cursor)?;
                let value = if parser.cursor.eat_symbol(Symbol::Colon) {
                    Some(expression(parser)?)
                } else if named {
                    return Err(fault_here(
                        &mut parser.cursor,
                        FaultKind::ExpectedFieldValue,
                    ));
                } else {
                    None
                };

                Ok(Some(FieldValue { name, value }))
            })
        })?;

        Ok(FieldValues {
            values: values.into_iter().flatten().collect(),
            rest,
        })
    }

    /// `()`, or `(expression)`. `(a, b)` is not a tuple: tuples are written `.(a, b)`.
    fn parenthesized(&mut self) -> AbortResult<ExpressionId> {
        let start = self.cursor.bump().span;
        if self.cursor.eat_symbol(Symbol::RoundClose) {
            return Ok(self.alloc_kind(ExpressionKind::None, self.span_from(start)));
        }

        let inner = self.with_struct_literals(StructLiterals::Allowed, expression)?;
        if self.cursor.at_symbol(Symbol::Comma) {
            return Err(fault_here(&mut self.cursor, FaultKind::ParenthesizedTuple));
        }

        crate::expect_symbol(&mut self.cursor, Symbol::RoundClose)?;
        Ok(inner)
    }

    /// `if condition block [else (if | block)]`, at the `if`.
    fn if_expression(&mut self) -> AbortResult<If> {
        self.cursor.bump(); // `if`
        let condition = self.with_struct_literals(StructLiterals::Forbidden, expression)?;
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
        self.cursor.bump(); // `for`

        let kind = if self.at_endless_loop_head() {
            ForKind::Loop
        } else if self.foreach_head_follows() {
            self.foreach_head()?
        } else {
            ForKind::While(self.with_struct_literals(StructLiterals::Forbidden, expression)?)
        };

        if self.cursor.at(&TokenKind::Keyword(Keyword::Limit)) {
            // a fault, but the rest of the loop still parses
            let _ = fault_here(&mut self.cursor, FaultKind::Unsupported("`limit`".into()));
            self.cursor.bump();
            self.with_struct_literals(StructLiterals::Forbidden, expression)?;
        }

        let body = block(self)?;
        Ok(For {
            label: None,
            kind,
            body,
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

    fn foreach_head(&mut self) -> AbortResult<ForKind> {
        let first: DeclarePattern = binding_pattern(self)?;
        let (index, element) = if self.cursor.eat_symbol(Symbol::Comma) {
            (Some(first), binding_pattern(self)?)
        } else {
            (None, first)
        };

        if !self.cursor.eat(&TokenKind::Keyword(Keyword::In)) {
            return Err(expected(&mut self.cursor, "`in`"));
        }

        let collection = self.with_struct_literals(StructLiterals::Forbidden, expression)?;
        Ok(ForKind::Foreach {
            index,
            element,
            collection,
        })
    }
}

struct FieldValues {
    values: Vec<FieldValue>,
    rest: bool,
}

fn binding(name: Ident) -> ExpressionKind {
    ExpressionKind::Binding(VariablePattern::Variable(name))
}
