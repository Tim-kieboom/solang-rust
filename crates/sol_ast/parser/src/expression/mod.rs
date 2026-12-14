//! Expression machinery (GRAMMAR section 5): precedence climbing, prefix operators, postfix chains, ranges
//! and call arguments. The parser supplies the leaves and the arena through [`ExprHost`]:
//! `primary` is everything that starts an expression by itself (literals, names and their calls, `this`,
//! `(expr)`, blocks, `if` / `for` / `match`, array / tuple / struct literals).
//!
//! No operator is named in the loops: the one table lives in `ast` (`BinaryOperatorKind`).

mod match_expression;
mod primary;

pub use match_expression::{match_expression, match_pattern};

use ast::{
    Argument, AssignType, Assoc, BinaryOperatorKind, Expression, ExpressionId, ExpressionKind,
    Fault, FaultKind, Spanned, UnaryOperatorKind,
};
use tokenizer::{
    Cursor,
    token::{Ident, Literal, TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::{Precedence, collections::array::Arr, span::Span};

use crate::{
    AbortResult, HasCursor, Report,
    generic_args_follow,
    support::{expect_symbol, expected, fault_here},
    list, type_arguments,
};

/// What the expression helpers need from the parser.
pub trait ExpressionHost<'src, 'a>: HasCursor<'src, 'a> {
    fn alloc_expression(&mut self, expression: Expression) -> ExpressionId;

    fn span_of(&mut self, id: ExpressionId) -> Span;

    /// One expression leaf: literal, name (with its call), `this`, `(expr)`, block, `if` / `for` / `match`,
    /// array / tuple / struct literal. Must consume at least one token or record a fault.
    fn primary(&mut self) -> AbortResult<ExpressionId>;

    /// Runs `f` with struct literals allowed or not. They are not allowed in the head of an `if`, `for` or
    /// `match` (`if x {` is not a struct literal), and allowed again inside any bracket. A host without
    /// struct literals can ignore this.
    fn with_struct_literals<T>(&mut self, _allowed: bool, f: impl FnOnce(&mut Self) -> T) -> T
    where
        Self: Sized,
    {
        f(self)
    }
}

/// The lowest precedence a binary operator can have (ranges sit below it, at 0).
const FIRST_BINARY: Precedence = Precedence::new(1);

/// The assignment operator at `kind`, if any (`=`, `+=`, ...). Assignment is a statement, so the statement
/// parser calls this after parsing a place expression.
pub fn assign_operator(kind: &TokenKind) -> Option<AssignType> {
    match kind {
        TokenKind::Symbol(symbol) => AssignType::from_symbool(*symbol),
        _ => None,
    }
}

/// The binary operator at `kind`, if any. Ranges are not binary operators here (they have optional
/// operands and no chaining, see [`expression`]).
pub fn binary_operator(kind: &TokenKind) -> Option<BinaryOperatorKind> {
    let TokenKind::Symbol(symbol) = kind else {
        return None;
    };

    BinaryOperatorKind::from_symbol(*symbol).filter(|op| !op.is_range())
}

fn is_range_operator(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Symbol(Symbol::Range | Symbol::RangeInclusive)
    )
}

/// Whether `kind` can start an expression. `{` is deliberately not included: after a range `..` it would make
/// `for i in 0.. { }` ambiguous, a block as a range end must be parenthesised.
pub fn starts_expression(kind: &TokenKind) -> bool {
    match kind {
        TokenKind::Literal(_) | TokenKind::Ident(_) | TokenKind::InternalType(_) => true,
        TokenKind::Keyword(keyword) => matches!(
            keyword,
            Keyword::True
                | Keyword::False
                | Keyword::This
                | Keyword::If
                | Keyword::For
                | Keyword::Match
        ),
        TokenKind::Symbol(symbol) => matches!(
            symbol,
            Symbol::RoundOpen
                | Symbol::SquareOpen
                | Symbol::Sub
                | Symbol::Not
                | Symbol::And
                | Symbol::LogicalAnd
                | Symbol::Mul
                | Symbol::Pow
                | Symbol::Dot
        ),
        _ => false,
    }
}

/// A full expression, including a range (GRAMMAR 5.9). Records one fault and returns `Abort` when none starts.
pub fn expression<'src, 'a, P: ExpressionHost<'src, 'a>>(
    parser: &mut P,
) -> AbortResult<ExpressionId> {
    parser.nested(range_level)
}

/// `[expr] '..' [expr]`, lowest precedence, non-associative.
fn range_level<'src, 'a, P: ExpressionHost<'src, 'a>>(parser: &mut P) -> AbortResult<ExpressionId> {
    if is_range_operator(parser.cursor().kind()) {
        return range(parser, None);
    }

    let start = binary(parser, FIRST_BINARY)?;
    let cursor = parser.cursor();
    if is_range_operator(cursor.kind()) && !cursor.endline_before() {
        return range(parser, Some(start));
    }

    Ok(start)
}

/// At the `..` / `..=`. An end that starts on the next line is not taken: `r := 1..` ends the statement.
fn range<'src, 'a, P: ExpressionHost<'src, 'a>>(
    parser: &mut P,
    start: Option<ExpressionId>,
) -> AbortResult<ExpressionId> {
    let operator = parser.cursor().bump();
    let inclusive = matches!(operator.kind, TokenKind::Symbol(Symbol::RangeInclusive));

    let cursor = parser.cursor();
    let has_end = !cursor.endline_before() && starts_expression(cursor.kind());
    let end = if has_end {
        Some(parser.nested(|p| binary(p, FIRST_BINARY))?)
    } else {
        None
    };

    if inclusive && end.is_none() {
        return Err(fault_here(
            parser.cursor(),
            FaultKind::InclusiveRangeWithoutEnd,
        ));
    }

    if is_range_operator(parser.cursor().kind()) {
        return Err(fault_here(parser.cursor(), FaultKind::ChainedRange));
    }

    let mut span = operator.span;
    for id in [start, end].into_iter().flatten() {
        span = span.combine(parser.span_of(id));
    }

    Ok(parser.alloc_expression(Spanned::new(
        ExpressionKind::Range {
            start,
            end,
            inclusive,
        },
        span,
    )))
}

/// Precedence climbing over the binary operators of `ast`, operators of at least `min`.
///
/// - a token with `endline_before` ends the expression (a line starting with an operator is a new statement);
/// - the right operand may start on the next line (a newline after an operator is ignored);
/// - non-chainable operators (`a < b < c`) are a fault.
pub fn binary<'src, 'a, P: ExpressionHost<'src, 'a>>(
    parser: &mut P,
    min: Precedence,
) -> AbortResult<ExpressionId> {
    let mut left = unary(parser)?;
    loop {
        let cursor = parser.cursor();
        if cursor.endline_before() {
            break;
        }

        let Some(kind) = binary_operator(cursor.kind()) else {
            break;
        };

        let precedence = kind.precedence();
        if precedence < min {
            break;
        }

        let operator = Spanned::new(kind, cursor.bump().span);
        let next_min = match kind.assoc() {
            Assoc::Right => precedence,
            Assoc::Left | Assoc::None => precedence.increment(),
        };

        let right = parser.nested(|p| binary(p, next_min))?;
        let span = parser.span_of(left).combine(parser.span_of(right));
        left = parser.alloc_expression(Spanned::new(
            ExpressionKind::Binary {
                left,
                operator,
                right,
            },
            span,
        ));

        if kind.assoc() == Assoc::None {
            let cursor = parser.cursor();
            let chained = !cursor.endline_before()
                && binary_operator(cursor.kind()).is_some_and(|next| {
                    next.precedence() == precedence && next.assoc() == Assoc::None
                });
            if chained {
                return Err(fault_here(parser.cursor(), FaultKind::ChainedOperator));
            }
        }
    }

    Ok(left)
}

/// Prefix operators `-` `!` `&` `&mut` `*`, then a postfix chain. A `-` that directly touches a number is a
/// negative literal (GRAMMAR 1.1).
pub fn unary<'src, 'a, P: ExpressionHost<'src, 'a>>(parser: &mut P) -> AbortResult<ExpressionId> {
    parser.nested(unary_inner)
}

fn unary_inner<'src, 'a, P: ExpressionHost<'src, 'a>>(parser: &mut P) -> AbortResult<ExpressionId> {
    let TokenKind::Symbol(symbol) = parser.cursor().kind().clone() else {
        return operand(parser);
    };

    match symbol {
        Symbol::Sub => {
            if let Some(literal) = negative_literal(parser)? {
                return postfix(parser, literal);
            }

            prefix(parser, |inner, span| ExpressionKind::Unary {
                left: inner,
                operator: Spanned::new(UnaryOperatorKind::Negative, span),
            })
        }
        Symbol::Not => prefix(parser, |inner, span| ExpressionKind::Unary {
            left: inner,
            operator: Spanned::new(UnaryOperatorKind::Not, span),
        }),
        Symbol::And => {
            parser.cursor().bump();
            let mutable = parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut));
            let start = parser.cursor().prev_span();
            let inner = unary(parser)?;
            Ok(wrap(
                parser,
                start,
                ExpressionKind::Ref {
                    left: inner,
                    mutable,
                },
                inner,
            ))
        }
        // `&&x` is one token: a reference to a reference
        Symbol::LogicalAnd => {
            let start = Some(parser.cursor().bump().span);
            let mutable = parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut));
            let inner = unary(parser)?;
            let middle = wrap(
                parser,
                start,
                ExpressionKind::Ref {
                    left: inner,
                    mutable,
                },
                inner,
            );
            Ok(wrap(
                parser,
                start,
                ExpressionKind::Ref {
                    left: middle,
                    mutable: false,
                },
                middle,
            ))
        }
        Symbol::Mul => prefix(parser, |inner, _| ExpressionKind::Deref(inner)),
        // `**x` is one token: a deref of a deref
        Symbol::Pow => {
            let start = Some(parser.cursor().bump().span);
            let inner = unary(parser)?;
            let middle = wrap(parser, start, ExpressionKind::Deref(inner), inner);
            Ok(wrap(parser, start, ExpressionKind::Deref(middle), middle))
        }
        _ => operand(parser),
    }
}

/// One prefix operator token, then its operand.
fn prefix<'src, 'a, P: ExpressionHost<'src, 'a>>(
    parser: &mut P,
    build: impl FnOnce(ExpressionId, Span) -> ExpressionKind,
) -> AbortResult<ExpressionId> {
    let operator_span = parser.cursor().bump().span;
    let inner = unary(parser)?;
    Ok(wrap(
        parser,
        Some(operator_span),
        build(inner, operator_span),
        inner,
    ))
}

/// Allocates `kind` spanning from `start` (if known) to the end of `inner`.
fn wrap<'src, 'a, P: ExpressionHost<'src, 'a>>(
    parser: &mut P,
    start: Option<Span>,
    kind: ExpressionKind,
    inner: ExpressionId,
) -> ExpressionId {
    let inner_span = parser.span_of(inner);
    let span = match start {
        Some(start) => start.combine(inner_span),
        None => inner_span,
    };
    parser.alloc_expression(Spanned::new(kind, span))
}

fn operand<'src, 'a, P: ExpressionHost<'src, 'a>>(p: &mut P) -> AbortResult<ExpressionId> {
    let base = p.primary()?;
    postfix(p, base)
}

/// `-` directly followed (no space) by a number: consumes both tokens and returns the negative literal.
/// `None` (nothing consumed) when it is not that. A number that does not fit is a fault (both tokens consumed).
pub(crate) fn fold_negative_literal(
    cursor: &mut Cursor<'_, '_, Fault>,
) -> AbortResult<Option<(Literal, Span)>> {
    if !cursor.at_symbol(Symbol::Sub) {
        return Ok(None);
    }

    let minus = cursor.token().clone();
    let number = cursor.nth(1).clone();
    if !number.touches(&minus) {
        return Ok(None);
    }

    let literal = match &number.kind {
        TokenKind::Literal(Literal::Uint(value)) => match i64::try_from(-i128::from(*value)) {
            Ok(value) => Literal::Int(value),
            Err(_) => {
                cursor.bump();
                cursor.bump();
                let span = minus.span.combine(number.span);
                let kind = FaultKind::IntegerOutOfRange;
                return Err(cursor.faults_mut().error(kind, span));
            }
        },
        TokenKind::Literal(Literal::Float(value)) => Literal::Float(-*value),
        _ => return Ok(None),
    };

    cursor.bump();
    cursor.bump();
    Ok(Some((literal, minus.span.combine(number.span))))
}

/// `-` directly followed (no space) by a number: one negative literal. `None` when it is a plain unary minus.
fn negative_literal<'src, 'a, P: ExpressionHost<'src, 'a>>(
    parser: &mut P,
) -> AbortResult<Option<ExpressionId>> {
    let Some((literal, span)) = fold_negative_literal(parser.cursor())? else {
        return Ok(None);
    };

    Ok(Some(parser.alloc_expression(Spanned::new(
        ExpressionKind::Literal(literal),
        span,
    ))))
}

/// `.name`, `.name(args)`, `.copy`, `[index]`, `?` after `base`.
///
/// A `.` continues the expression across a newline (`object\n.method()`) but only when a member name follows
/// (a `.(` or `.{` on a new line is a literal that starts a new statement). `[` and `?` must be on the same
/// line.
pub fn postfix<'src, 'a, P: ExpressionHost<'src, 'a>>(
    parser: &mut P,
    mut base: ExpressionId,
) -> AbortResult<ExpressionId> {
    loop {
        let cursor = parser.cursor();
        let same_line = !cursor.endline_before();
        let TokenKind::Symbol(symbol) = cursor.kind().clone() else {
            return Ok(base);
        };

        base = match symbol {
            Symbol::Dot => {
                let follows = &cursor.nth(1).kind;
                let is_member = matches!(
                    follows,
                    TokenKind::Ident(_)
                        | TokenKind::Keyword(Keyword::Copy)
                        | TokenKind::Literal(Literal::Uint(_) | Literal::Float(_))
                );
                if !is_member {
                    return Ok(base);
                }

                member(parser, base)?
            }
            Symbol::SquareOpen if same_line => index(parser, base)?,
            Symbol::Question if same_line => {
                let end = parser.cursor().bump().span;
                let span = parser.span_of(base).combine(end);
                parser.alloc_expression(Spanned::new(ExpressionKind::Try(base), span))
            }
            _ => return Ok(base),
        };
    }
}

/// At the `.` of `.name`, `.name(args)` or `.copy`.
fn member<'src, 'a, P: ExpressionHost<'src, 'a>>(
    parser: &mut P,
    base: ExpressionId,
) -> AbortResult<ExpressionId> {
    parser.cursor().bump(); // `.`
    let token = parser.cursor().bump();
    let base_span = parser.span_of(base);

    let name = match token.kind {
        TokenKind::Keyword(Keyword::Copy) => {
            let span = base_span.combine(token.span);
            return Ok(parser.alloc_expression(Spanned::new(ExpressionKind::Copy(base), span)));
        }
        TokenKind::Ident(name) => name,
        // `t.0`: the field of a tuple, named by its position
        TokenKind::Literal(Literal::Uint(position)) => {
            let text = position.to_string();
            Ident::new(parser.cursor().factory_mut(), &text, token.span)
        }
        // `t.0.1` lexes as `t` `.` `0.1`
        TokenKind::Literal(Literal::Float(_)) => {
            let span = token.span;
            return Err(parser.cursor().faults_mut().error(FaultKind::ChainedTupleIndex, span));
        }
        _ => {
            return Err(fault_here(parser.cursor(), FaultKind::ExpectedMemberName));
        }
    };

    let cursor = parser.cursor();
    let mut generics = Arr::new();
    if cursor.at_symbol(Symbol::Lesser) && generic_args_follow(cursor) {
        generics = type_arguments(parser)?;
        if !parser.cursor().at_symbol(Symbol::RoundOpen) {
            return Err(expected(parser.cursor(), "`(` after the type arguments"));
        }
    }

    let cursor = parser.cursor();
    if cursor.at_symbol(Symbol::RoundOpen) && !cursor.endline_before() {
        let args = call_args(parser)?;
        let span = base_span.combine(parser.cursor().prev_span().unwrap_or(token.span));
        return Ok(parser.alloc_expression(Spanned::new(
            ExpressionKind::Call {
                name,
                generics,
                args,
                callee: Some(base),
            },
            span,
        )));
    }

    let span = base_span.combine(token.span);
    Ok(parser.alloc_expression(Spanned::new(
        ExpressionKind::Field { target: base, name },
        span,
    )))
}

/// At the `[` of `base[index]`. The index may be a range; an empty index is a fault.
fn index<'src, 'a, P: ExpressionHost<'src, 'a>>(
    parser: &mut P,
    base: ExpressionId,
) -> AbortResult<ExpressionId> {
    parser.cursor().bump(); // `[`
    if parser.cursor().at_symbol(Symbol::SquareClose) {
        return Err(fault_here(parser.cursor(), FaultKind::EmptyIndex));
    }

    let index = parser.with_struct_literals(true, expression)?;
    let close = expect_symbol(parser.cursor(), Symbol::SquareClose)?;
    let span = parser.span_of(base).combine(close.span);
    Ok(parser.alloc_expression(Spanned::new(
        ExpressionKind::Index {
            target: base,
            index,
        },
        span,
    )))
}

/// `( arg, ... )` with `arg = expr | IDENT ':' expr`. Named arguments follow all positional ones.
pub fn call_args<'src, 'a, P: ExpressionHost<'src, 'a>>(
    parser: &mut P,
) -> AbortResult<Arr<Argument>> {
    let mut seen_named = false;
    let args = parser.with_struct_literals(true, |parser| {
        list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
            argument(parser, &mut seen_named)
        })
    })?;
    Ok(Arr::from_vec(args))
}

fn argument<'src, 'a, P: ExpressionHost<'src, 'a>>(
    parser: &mut P,
    seen_named: &mut bool,
) -> AbortResult<Argument> {
    let cursor = parser.cursor();
    let is_named = matches!(cursor.kind(), TokenKind::Ident(_))
        && matches!(cursor.nth(1).kind, TokenKind::Symbol(Symbol::Colon));

    if is_named {
        let TokenKind::Ident(name) = parser.cursor().bump().kind else {
            return Err(crate::Abort);
        };
        parser.cursor().bump(); // `:`
        *seen_named = true;
        let value = expression(parser)?;
        return Ok(Argument {
            name: Some(name),
            value,
        });
    }

    let start = parser.cursor().span();
    let value = expression(parser)?;
    if *seen_named {
        let kind = FaultKind::PositionalAfterNamed;
        return Err(parser.cursor().faults_mut().error(kind, start));
    }

    Ok(Argument { name: None, value })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Run, run, show};
    use ast::Fault;

    /// Parses `src` as an expression: the s-expression, what is left, and the fault messages.
    fn parse(src: &str) -> (String, String, Vec<String>) {
        let Run {
            result,
            faults,
            left,
        } = run(src, |p| {
            let result = expression(p);
            result.map(|id| show(&p.exprs, id))
        });
        (
            result.unwrap_or_else(|_| "<abort>".to_string()),
            left,
            faults.iter().map(messages).collect(),
        )
    }

    fn messages(fault: &Fault) -> String {
        fault.kind.to_string()
    }

    /// Parses `src` expecting no fault and nothing left over.
    fn ok(src: &str) -> String {
        let (shown, left, faults) = parse(src);
        assert!(faults.is_empty(), "{src}: {faults:?}");
        assert_eq!(left, "", "{src}");
        shown
    }

    /// Parses `src` expecting an `Abort` and exactly one fault containing `needle`.
    fn fails(src: &str, needle: &str) {
        let (shown, _, faults) = parse(src);
        assert_eq!(shown, "<abort>", "{src}");
        assert_eq!(faults.len(), 1, "{src}: {faults:?}");
        assert!(faults[0].contains(needle), "{src}: {faults:?}");
    }

    #[test]
    fn leaves() {
        assert_eq!(ok("1"), "1");
        assert_eq!(ok("a"), "a");
        assert_eq!(ok("true"), "true");
        assert_eq!(ok("(a)"), "a");
        assert_eq!(ok("()"), "()");
    }

    #[test]
    fn binary_precedence() {
        assert_eq!(ok("a + b * c"), "(+ a (* b c))");
        assert_eq!(ok("a * b + c"), "(+ (* a b) c)");
        assert_eq!(ok("(a + b) * c"), "(* (+ a b) c)");
        assert_eq!(ok("a || b && c"), "(|| a (&& b c))");
        assert_eq!(ok("a && b || c"), "(|| (&& a b) c)");
        assert_eq!(ok("a == b && c != d"), "(&& (== a b) (!= c d))");
        assert_eq!(ok("a | b ^ c & d"), "(| a (^ b (& c d)))");
        assert_eq!(ok("a << b + c"), "(<< a (+ b c))");
        assert_eq!(ok("a + b << c"), "(<< (+ a b) c)");
        assert_eq!(ok("a < b + c"), "(< a (+ b c))");
    }

    #[test]
    fn left_associativity() {
        assert_eq!(ok("a - b - c"), "(- (- a b) c)");
        assert_eq!(ok("a / b / c"), "(/ (/ a b) c)");
        assert_eq!(ok("a + b + c"), "(+ (+ a b) c)");
        assert_eq!(ok("a && b && c"), "(&& (&& a b) c)");
    }

    #[test]
    fn power_is_right_associative_and_above_multiplication() {
        assert_eq!(ok("a ** b ** c"), "(** a (** b c))");
        assert_eq!(ok("a * b ** c"), "(* a (** b c))");
        assert_eq!(ok("a ** b * c"), "(* (** a b) c)");
    }

    #[test]
    fn root_is_an_ordinary_operator_above_power() {
        // GRAMMAR O6: `2</4 == 2`
        assert_eq!(ok("2</4 == 2"), "(== (</ 2 4) 2)");
        assert_eq!(ok("a ** b </ c"), "(** a (</ b c))");
    }

    #[test]
    fn comparisons_do_not_chain() {
        fails("a < b < c", "cannot be chained");
        fails("a == b == c", "cannot be chained");
        fails("a < b == c", "cannot be chained");
        assert_eq!(ok("(a < b) == c"), "(== (< a b) c)");
        assert_eq!(ok("a < b && b < c"), "(&& (< a b) (< b c))");
    }

    #[test]
    fn unary_operators() {
        assert_eq!(ok("-a"), "(neg a)");
        assert_eq!(ok("!a"), "(not a)");
        assert_eq!(ok("- a"), "(neg a)");
        assert_eq!(ok("!!a"), "(not (not a))");
        assert_eq!(ok("-a * b"), "(* (neg a) b)");
        assert_eq!(ok("!a && b"), "(&& (not a) b)");
        assert_eq!(ok("-a.b"), "(neg (. a b))");
        assert_eq!(ok("&a"), "(ref a)");
        assert_eq!(ok("&mut a"), "(refmut a)");
        assert_eq!(ok("*a"), "(deref a)");
        assert_eq!(ok("&&a"), "(ref (ref a))");
        assert_eq!(ok("**a"), "(deref (deref a))");
        assert_eq!(ok("*a + 1"), "(+ (deref a) 1)");
        assert_eq!(ok("&a.b"), "(ref (. a b))");
    }

    #[test]
    fn negative_literals() {
        // GRAMMAR 1.1
        assert_eq!(ok("-1"), "-1");
        assert_eq!(ok("-1.5"), "-1.5");
        assert_eq!(ok("a-1"), "(- a 1)");
        assert_eq!(ok("a - 1"), "(- a 1)");
        assert_eq!(ok("a+-1"), "(+ a -1)");
        assert_eq!(ok("a - -1"), "(- a -1)");
        assert_eq!(ok("a--1"), "(- a -1)");
        assert_eq!(ok("- 1"), "(neg 1)"); // with a space it is a unary minus
        assert_eq!(ok("-a"), "(neg a)");
        assert_eq!(ok("2 * -3"), "(* 2 -3)");
        assert_eq!(ok("-1 + 2"), "(+ -1 2)");
        assert_eq!(ok("--1"), "(neg -1)");
    }

    #[test]
    fn negative_literal_range() {
        assert_eq!(ok("-9223372036854775808"), "-9223372036854775808");
        fails("-9223372036854775809", "out of range");
        fails("-18446744073709551615", "out of range");
        assert_eq!(ok("9223372036854775809"), "9223372036854775809"); // positive u64 is fine
    }

    #[test]
    fn newline_rules() {
        // a newline after an operator is ignored
        assert_eq!(ok("a +\n b"), "(+ a b)");
        assert_eq!(ok("a &&\n\n b"), "(&& a b)");
        // a token with a newline before it ends the expression
        let (shown, left, faults) = parse("a\n+ b");
        assert_eq!(shown, "a");
        assert_eq!(left, "+ b");
        assert!(faults.is_empty());
        let (shown, left, _) = parse("a\n-1");
        assert_eq!(shown, "a");
        assert_eq!(left, "- 1");
    }

    #[test]
    fn calls_and_arguments() {
        assert_eq!(ok("f()"), "(call f)");
        assert_eq!(ok("f(1, 2)"), "(call f 1 2)");
        assert_eq!(ok("f(1, 2,)"), "(call f 1 2)");
        assert_eq!(ok("f(a: 1, b: 2)"), "(call f a:1 b:2)");
        assert_eq!(ok("f(1, b: 2)"), "(call f 1 b:2)");
        assert_eq!(ok("f(a + 1, g(2))"), "(call f (+ a 1) (call g 2))");
        assert_eq!(ok("f(\n 1,\n 2,\n)"), "(call f 1 2)");
        assert_eq!(ok("f(a: b)"), "(call f a:b)");
    }

    #[test]
    fn argument_errors() {
        let (_, _, faults) = parse("f(1, a: 2, 3)");
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(faults[0].contains("positional"));
        // missing comma, and a newline before the closer without a trailing comma
        let (_, _, faults) = parse("f(1 2)");
        assert_eq!(faults.len(), 1);
        let (_, _, faults) = parse("f(\n 1,\n 2\n)");
        assert_eq!(faults.len(), 1);
    }

    #[test]
    fn members_and_method_calls() {
        assert_eq!(ok("a.b"), "(. a b)");
        assert_eq!(ok("a.b.c"), "(. (. a b) c)");
        assert_eq!(ok("a.m()"), "(call m a)");
        assert_eq!(ok("a.m(1, 2)"), "(call m a 1 2)");
        assert_eq!(ok("a.b.m(1).c"), "(. (call m (. a b) 1) c)");
        assert_eq!(ok("a.copy"), "(copy a)");
        assert_eq!(ok("a.b.copy.c"), "(. (copy (. a b)) c)");
        assert_eq!(ok("f(1).m()"), "(call m (call f 1))");
    }

    #[test]
    fn a_dot_continues_across_a_newline() {
        assert_eq!(
            ok("obj\n.first()\n.second()"),
            "(call second (call first obj))"
        );
        assert_eq!(ok("a\n   .b"), "(. a b)");
    }

    #[test]
    fn a_dot_that_is_not_a_member_does_not_continue() {
        // `.(` on a new line is a tuple literal that starts the next statement
        let (shown, left, faults) = parse("a\n.(1, 2)");
        assert_eq!(shown, "a");
        assert_eq!(left, ". ( 1 , 2 )");
        assert!(faults.is_empty());
    }

    #[test]
    fn index_and_try() {
        assert_eq!(ok("a[0]"), "(idx a 0)");
        assert_eq!(ok("a[i + 1]"), "(idx a (+ i 1))");
        assert_eq!(ok("a[0][1]"), "(idx (idx a 0) 1)");
        assert_eq!(ok("a.b[0].c"), "(. (idx (. a b) 0) c)");
        assert_eq!(ok("a?"), "(? a)");
        assert_eq!(ok("a.m()?"), "(? (call m a))");
        assert_eq!(ok("a[0]?"), "(? (idx a 0))");
        assert_eq!(ok("f(x)?.y"), "(. (? (call f x)) y)");
    }

    #[test]
    fn index_and_try_must_be_on_the_same_line() {
        // `[` and `?` at the start of a line start a new statement
        let (shown, left, _) = parse("a\n[1, 2]");
        assert_eq!(shown, "a");
        assert_eq!(left, "[ 1 , 2 ]");
        let (shown, left, _) = parse("a\n?");
        assert_eq!(shown, "a");
        assert_eq!(left, "?");
    }

    #[test]
    fn postfix_binds_tighter_than_binary_and_prefix() {
        assert_eq!(ok("a.b + c.d"), "(+ (. a b) (. c d))");
        assert_eq!(ok("-a[0]"), "(neg (idx a 0))");
        assert_eq!(ok("!a.b()"), "(not (call b a))");
        assert_eq!(ok("*a.b"), "(deref (. a b))");
        assert_eq!(ok("-1.b"), "(. -1 b)");
    }

    #[test]
    fn ranges() {
        assert_eq!(ok("a..b"), "(.. a b)");
        assert_eq!(ok("a..=b"), "(..= a b)");
        assert_eq!(ok("a.."), "(.. a _)");
        assert_eq!(ok("..b"), "(.. _ b)");
        assert_eq!(ok("..=b"), "(..= _ b)");
        assert_eq!(ok(".."), "(.. _ _)");
        assert_eq!(ok("0..10"), "(.. 0 10)");
        assert_eq!(ok("1..=5"), "(..= 1 5)");
        assert_eq!(ok("a + 1..b * 2"), "(.. (+ a 1) (* b 2))");
        assert_eq!(ok("a < b..c"), "(.. (< a b) c)");
        assert_eq!(ok("-1..-5"), "(.. -1 -5)");
    }

    #[test]
    fn ranges_in_an_index() {
        assert_eq!(ok("a[1..3]"), "(idx a (.. 1 3))");
        assert_eq!(ok("a[1..=3]"), "(idx a (..= 1 3))");
        assert_eq!(ok("a[start..]"), "(idx a (.. start _))");
        assert_eq!(ok("a[..end]"), "(idx a (.. _ end))");
        assert_eq!(ok("a[..]"), "(idx a (.. _ _))");
        assert_eq!(ok("a[i..i + 2]"), "(idx a (.. i (+ i 2)))");
    }

    #[test]
    fn range_errors() {
        fails("a..b..c", "cannot be chained");
        fails("1..=", "needs an end");
        fails("..=", "needs an end");
        fails("a[]", "cannot be empty");
    }

    #[test]
    fn an_open_range_ends_at_the_newline() {
        let (shown, left, faults) = parse("a..\nb");
        assert_eq!(shown, "(.. a _)");
        assert_eq!(left, "b");
        assert!(faults.is_empty());
    }

    #[test]
    fn a_block_is_not_a_range_end() {
        // `for i in 0.. { }`: the `{` belongs to the loop
        let (shown, left, faults) = parse("0.. { }");
        assert_eq!(shown, "(.. 0 _)");
        assert_eq!(left, "{ }");
        assert!(faults.is_empty());
    }

    #[test]
    fn missing_operands_are_one_fault() {
        fails("", "`an expression`");
        fails("+", "`an expression`");
        let (_, _, faults) = parse("a +");
        assert_eq!(faults.len(), 1);
        let (_, _, faults) = parse("-");
        assert_eq!(faults.len(), 1);
        let (_, _, faults) = parse("a.");
        assert_eq!(faults.len(), 0); // `a` then a dangling `.` is left for the caller
        let (_, _, faults) = parse("(a");
        assert_eq!(faults.len(), 1);
    }

    #[test]
    fn spans_cover_the_whole_expression() {
        let Run { result, .. } = run("a + b * c", |p| {
            let id = expression(p).ok();
            id.map(|id| {
                let span = p.exprs.force_get(id).span;
                (span.start.offset, span.end.offset)
            })
        });
        let (start, end) = result.unwrap_or_default();
        assert!(end > start + 7, "{start}..{end}");
    }

    #[test]
    fn operator_tables() {
        use tokenizer::token::TokenKind::Symbol as S;
        assert_eq!(
            binary_operator(&S(Symbol::Add)),
            Some(BinaryOperatorKind::Add)
        );
        assert_eq!(
            binary_operator(&S(Symbol::Root)),
            Some(BinaryOperatorKind::Root)
        );
        assert_eq!(binary_operator(&S(Symbol::Range)), None);
        assert_eq!(binary_operator(&S(Symbol::Assign)), None);
        assert_eq!(binary_operator(&S(Symbol::Comma)), None);
        assert_eq!(
            assign_operator(&S(Symbol::Assign)),
            Some(AssignType::Assign)
        );
        assert_eq!(
            assign_operator(&S(Symbol::AddAssign)),
            Some(AssignType::AddAssign)
        );
        assert_eq!(assign_operator(&S(Symbol::Add)), None);

        // the grammar table (GRAMMAR 5) is the ast table
        let prec = |op: BinaryOperatorKind| op.precedence().as_u8();
        assert!(prec(BinaryOperatorKind::LogicalOr) < prec(BinaryOperatorKind::LogicalAnd));
        assert!(prec(BinaryOperatorKind::LogicalAnd) < prec(BinaryOperatorKind::Eq));
        assert!(prec(BinaryOperatorKind::Eq) < prec(BinaryOperatorKind::Or));
        assert!(prec(BinaryOperatorKind::Or) < prec(BinaryOperatorKind::Xor));
        assert!(prec(BinaryOperatorKind::Xor) < prec(BinaryOperatorKind::And));
        assert!(prec(BinaryOperatorKind::And) < prec(BinaryOperatorKind::ShiftLeft));
        assert!(prec(BinaryOperatorKind::ShiftLeft) < prec(BinaryOperatorKind::Add));
        assert!(prec(BinaryOperatorKind::Add) < prec(BinaryOperatorKind::Mul));
        assert!(prec(BinaryOperatorKind::Mul) < prec(BinaryOperatorKind::Pow));
        assert!(prec(BinaryOperatorKind::Pow) < prec(BinaryOperatorKind::Root));
        assert_eq!(BinaryOperatorKind::Pow.assoc(), Assoc::Right);
        assert_eq!(BinaryOperatorKind::Lesser.assoc(), Assoc::None);
        assert_eq!(BinaryOperatorKind::Add.assoc(), Assoc::Left);
    }

    #[test]
    fn starts_expression_matches_what_primary_can_begin_with() {
        let starts = |src: &str| run(src, |p| starts_expression(p.cursor().kind())).result;
        for src in [
            "1", "a", "true", "this", "if", "(", "[", "-", "!", "&", "*", ".", "int",
        ] {
            assert!(starts(src), "{src}");
        }
        for src in ["{", ")", "]", ",", ":=", "+", "..", "else", "in", ";"] {
            assert!(!starts(src), "{src}");
        }
    }

    #[test]
    fn deep_nesting_is_a_fault_not_a_stack_overflow() {
        for src in [
            format!("{}a", "-".repeat(10_000)),
            format!("{}a{}", "(".repeat(10_000), ")".repeat(10_000)),
            format!("a{}", "[0".repeat(5_000) + &"]".repeat(5_000)),
            format!("{}a", "a + ".repeat(10_000)),
        ] {
            let Run { result, faults, .. } = run(&src, |p| expression(p));
            // either it parsed (iterative paths) or it stopped with the depth fault, never a crash
            if result.is_err() {
                assert!(
                    faults
                        .iter()
                        .any(|f| f.kind.to_string().contains("too deeply"))
                );
            }
        }
    }

    #[test]
    fn every_prefix_terminates() {
        let src = "a.m(1, b: -2)[x..=y + 1]? + *c </ 2 ** -d && !e.copy";
        for end in 0..=src.len() {
            let _ = run(&src[..end], |p| expression(p));
        }
    }

    #[test]
    fn depth_is_restored_after_an_expression() {
        let Run { result, .. } = run("a + (b * -c)[0]", |p| {
            let ok = expression(p).is_ok();
            (ok, p.depth().level())
        });
        assert_eq!(result, (true, 0));
    }
}
