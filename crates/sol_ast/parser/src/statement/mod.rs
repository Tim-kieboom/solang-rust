//! Statements (GRAMMAR section 4): terminators, blocks, declarations, assignments, `return`.
//!
//! The parser supplies the arenas through [`StatementHost`] (on top of [`ExpressionHost`], which supplies the
//! expression leaves). Items are in `function.rs` and `item.rs`.

mod pattern;

pub use pattern::{binding_pattern, declare_pattern, modifier};

use ast::{
    BinaryOperatorKind, BodyId, Declare, Expression, ExpressionId, ExpressionKind, FaultKind,
    Function, FunctionId, Spanned, Statement, StatementId, StatementKind, TypeModifier, Visibility,
};
use tokenizer::{
    Cursor,
    token::{TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::span::Span;

use crate::item::{FunctionScope, function, visibility};
use crate::{
    Abort, AbortResult, ExpressionHost, Progress, Report, Scope, StatementStart, assign_operator,
    expect_symbol, expression, fault_here, recover_statement, starts_expression,
    statement_start,
};

type SourceCursor<'source, 'sinks> = Cursor<'source, 'sinks, ast::Fault>;

/// What the statement helpers need from the parser, on top of the expression helpers.
pub trait StatementHost<'source, 'sinks>: ExpressionHost<'source, 'sinks> {
    fn alloc_statement(&mut self, statement: Statement) -> StatementId;

    fn alloc_body(&mut self, statements: Vec<StatementId>, span: Span) -> BodyId;

    fn alloc_function(&mut self, function: Function) -> FunctionId;

    /// A copy of the expression, to look at its shape (is it a place?).
    fn expression_kind(&mut self, id: ExpressionId) -> ExpressionKind;
}

/// A statement ends at `;`, at the `}` of the enclosing block, at the end of the file, or in front of a token
/// that starts a new line (GRAMMAR 1.2).
pub fn at_statement_end(cursor: &SourceCursor) -> bool {
    cursor.at_symbol(Symbol::SemiColon)
        || cursor.at_symbol(Symbol::CurlyClose)
        || cursor.at_endfile()
        || cursor.endline_before()
}

/// Ends the statement that was just parsed. Consumes a `;` (and returns `true`); a newline, `}` or the end of the
/// file also end it (`false`). Anything else is a fault: two statements on one line need a `;`.
pub fn finish_statement(cursor: &mut SourceCursor) -> AbortResult<bool> {
    if cursor.eat_symbol(Symbol::SemiColon) {
        return Ok(true);
    }

    if at_statement_end(cursor) {
        return Ok(false);
    }

    Err(fault_here(cursor, FaultKind::ExpectedStatementEnd))
}

/// Statements up to the `}` of the block ([`Scope::Block`]) or the end of the file ([`Scope::File`]); the
/// closer is not consumed. A statement that fails is recovered from, so one fault does not hide the next
/// statement and the list always ends. A `;` without a statement in front of it is a fault.
pub fn statement_list<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    scope: Scope,
) -> Vec<StatementId> {
    let mut statements = vec![];
    let mut progress = Progress::new(parser.cursor());
    loop {
        let cursor = parser.cursor();
        let at_closer = scope == Scope::Block && cursor.at_symbol(Symbol::CurlyClose);
        if cursor.at_endfile() || at_closer {
            return statements;
        }

        if cursor.at_symbol(Symbol::SemiColon) {
            // `;` only separates statements on one line, or turns a tail expression into a statement
            let _ = fault_here(cursor, FaultKind::EmptyStatement);
            cursor.bump();
            progress.ensure(cursor);
            continue;
        }

        let start = cursor.position();
        match statement(parser) {
            Ok(id) => statements.push(id),
            Err(Abort) => recover_statement(parser.cursor(), scope, start),
        }

        progress.ensure(parser.cursor());
    }
}

/// One statement, decided by [`statement_start`] without backtracking.
pub fn statement<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    parser.nested(statement_inner)
}

fn statement_inner<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    match statement_start(parser.cursor()) {
        StatementStart::Keyword(Keyword::Return) => return_statement(parser),
        StatementStart::Keyword(Keyword::Break | Keyword::Continue) => jump_statement(parser),
        StatementStart::Keyword(Keyword::If | Keyword::For | Keyword::Match)
        | StatementStart::Expression => expression_statement(parser),
        StatementStart::Keyword(_) => Err(fault_here(
            parser.cursor(),
            FaultKind::TopLevelKeywordInBody,
        )),
        StatementStart::Declare => declare(parser, DeclareScope::Local),
        StatementStart::Function => function(parser, FunctionScope::Nested),
        StatementStart::Method | StatementStart::MethodBlock | StatementStart::Cast => {
            Err(fault_here(parser.cursor(), FaultKind::MethodNotAtTopLevel))
        }
    }
}

/// Where a declaration sits: a local variable, or a global at the top level of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclareScope {
    /// Visibility is not allowed.
    Local,
    /// Must be `const` (GRAMMAR 2.5); visibility is allowed.
    Global,
}

/// `[vis] [mod] pattern [type] ':=' expression`
pub fn declare<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    scope: DeclareScope,
) -> AbortResult<StatementId> {
    let start = parser.cursor().span();
    let has_visibility = parser.cursor().at(&TokenKind::Keyword(Keyword::Pub));
    let visibility = visibility(parser.cursor())?;
    if has_visibility && scope == DeclareScope::Local {
        // a fault, but the rest still parses (GRAMMAR 4.5)
        let _ = fault_here(
            parser.cursor(),
            FaultKind::VisibilityNotAllowed("a local variable".into()),
        );
    }

    let modifier_span = parser.cursor().span();
    let pattern = declare_pattern(parser)?;
    if scope == DeclareScope::Global && pattern.modifier != TypeModifier::Comptime {
        let kind = match pattern.modifier {
            TypeModifier::Mut => FaultKind::GlobalMutable,
            _ => FaultKind::GlobalNotConst,
        };
        return Err(parser.cursor().faults_mut().error(kind, modifier_span));
    }

    expect_symbol(parser.cursor(), Symbol::Declare)?;
    let right = expression(parser)?;
    finish_statement(parser.cursor())?;

    let span = start.combine(parser.span_of(right));
    let declare = Declare {
        is_public: visibility != Visibility::Private,
        right,
        pattern,
        visibility,
    };
    Ok(parser.alloc_statement(Spanned::new(StatementKind::Declare(declare), span)))
}

/// `expression`, or `place assign_operator expression` (GRAMMAR 4.2, 4.4).
///
/// A compound assignment `a += b` is stored as `a = a + b` with `a` shared by both sides, like the tree
/// printer expects.
fn expression_statement<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let left = expression(parser)?;
    let Some(operator) = assign_operator(parser.cursor().kind()) else {
        let ends_semicolon = finish_statement(parser.cursor())?;
        let span = parser.span_of(left);
        return Ok(parser.alloc_statement(Spanned::new(
            StatementKind::Expression {
                value: left,
                ends_semicolon,
            },
            span,
        )));
    };

    let operator_span = parser.cursor().span();
    if operator == ast::AssignType::Declaration {
        let kind = FaultKind::DeclareTargetNotPattern;
        return Err(parser.cursor().faults_mut().error(kind, operator_span));
    }

    if !is_place(&parser.expression_kind(left)) {
        let span = parser.span_of(left);
        let kind = FaultKind::InvalidAssignTarget;
        return Err(parser.cursor().faults_mut().error(kind, span));
    }

    parser.cursor().bump(); // the assign operator
    let mut right = expression(parser)?;
    if operator != ast::AssignType::Assign {
        let name = operator.as_str().trim_end_matches('=');
        let Some(kind) = name.parse::<BinaryOperatorKind>().ok() else {
            let kind = FaultKind::Unsupported(format!("`{}`", operator.as_str()).into());
            return Err(parser.cursor().faults_mut().error(kind, operator_span));
        };

        let span = parser.span_of(left).combine(parser.span_of(right));
        right = parser.alloc_expression(Expression::new(
            ExpressionKind::Binary {
                left,
                operator: Spanned::new(kind, operator_span),
                right,
            },
            span,
        ));
    }

    finish_statement(parser.cursor())?;
    let span = parser.span_of(left).combine(parser.span_of(right));
    Ok(parser.alloc_statement(Spanned::new(StatementKind::Assign { left, right }, span)))
}

/// A variable, a field, an index or a dereference can be assigned to.
fn is_place(kind: &ExpressionKind) -> bool {
    matches!(
        kind,
        ExpressionKind::Binding(ast::VariablePattern::Variable(_))
            | ExpressionKind::Field { .. }
            | ExpressionKind::Index { .. }
            | ExpressionKind::Deref(_)
    )
}

/// `return [expression]`
fn return_statement<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let keyword = parser.cursor().bump().span;
    let cursor = parser.cursor();
    let has_value = !at_statement_end(cursor) && starts_expression(cursor.kind());
    let value = if has_value {
        Some(expression(parser)?)
    } else {
        None
    };

    finish_statement(parser.cursor())?;
    let span = match value {
        Some(value) => keyword.combine(parser.span_of(value)),
        None => keyword,
    };
    Ok(parser.alloc_statement(Spanned::new(StatementKind::Return { value }, span)))
}

/// `break` and `continue`. They have no value yet.
fn jump_statement<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let token = parser.cursor().bump();
    let kind = match token.kind {
        TokenKind::Keyword(Keyword::Break) => ExpressionKind::Break,
        _ => ExpressionKind::Continue,
    };

    let cursor = parser.cursor();
    if !at_statement_end(cursor) && starts_expression(cursor.kind()) {
        return Err(fault_here(cursor, FaultKind::JumpWithValue));
    }

    let ends_semicolon = finish_statement(parser.cursor())?;
    let value = parser.alloc_expression(Spanned::new(kind, token.span));
    Ok(parser.alloc_statement(Spanned::new(
        StatementKind::Expression {
            value,
            ends_semicolon,
        },
        token.span,
    )))
}

/// `{ statements }`. The last expression statement without a `;` is the value of the block.
pub fn block<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<BodyId> {
    parser.nested(|parser| {
        let open = expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;
        let statements = parser.with_struct_literals(true, |parser| statement_list(parser, Scope::Block));
        let close = expect_symbol(parser.cursor(), Symbol::CurlyClose)?;
        Ok(parser.alloc_body(statements, open.span.combine(close.span)))
    })
}

/// `=> expression`: a body that is one tail expression.
pub fn arrow_body<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<BodyId> {
    let arrow = expect_symbol(parser.cursor(), Symbol::Arrow)?;
    let value = expression(parser)?;
    let span = arrow.span.combine(parser.span_of(value));
    let statement = parser.alloc_statement(Spanned::new(
        StatementKind::Expression {
            value,
            ends_semicolon: false,
        },
        span,
    ));
    Ok(parser.alloc_body(vec![statement], span))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasCursor;
    use crate::testing::{Run, run};

    struct Outcome {
        shown: String,
        faults: Vec<String>,
        left: String,
    }

    /// Runs one statement.
    fn parse_statement(source: &str) -> Outcome {
        let Run {
            result,
            faults,
            left,
        } = run(source, |parser| {
            statement(parser).map(|id| parser.show_statement(id))
        });
        Outcome {
            shown: result.unwrap_or_else(|_| "<abort>".to_string()),
            faults: faults.iter().map(|fault| fault.kind.to_string()).collect(),
            left,
        }
    }

    /// Runs one block (`{ ... }`).
    fn parse_block(source: &str) -> Outcome {
        let Run {
            result,
            faults,
            left,
        } = run(source, |parser| {
            block(parser).map(|id| parser.show_body(id))
        });
        Outcome {
            shown: result.unwrap_or_else(|_| "<abort>".to_string()),
            faults: faults.iter().map(|fault| fault.kind.to_string()).collect(),
            left,
        }
    }

    /// A statement without faults and nothing left over.
    fn ok_statement(source: &str) -> String {
        let outcome = parse_statement(source);
        assert!(outcome.faults.is_empty(), "{source}: {:?}", outcome.faults);
        assert_eq!(outcome.left, "", "{source}");
        outcome.shown
    }

    fn ok_block(source: &str) -> String {
        let outcome = parse_block(source);
        assert!(outcome.faults.is_empty(), "{source}: {:?}", outcome.faults);
        assert_eq!(outcome.left, "", "{source}");
        outcome.shown
    }

    /// A statement that aborts with exactly one fault containing `needle`.
    fn fails_statement(source: &str, needle: &str) {
        let outcome = parse_statement(source);
        assert_eq!(outcome.shown, "<abort>", "{source}");
        assert_eq!(outcome.faults.len(), 1, "{source}: {:?}", outcome.faults);
        assert!(
            outcome.faults[0].contains(needle),
            "{source}: {:?}",
            outcome.faults
        );
    }

    #[test]
    fn declarations() {
        assert_eq!(ok_statement("a := 1"), "(declare a 1)");
        assert_eq!(ok_statement("mut a := 1"), "(declare mut a 1)");
        assert_eq!(ok_statement("const a := 1"), "(declare const a 1)");
        assert_eq!(ok_statement("a int := 1"), "(declare a:int 1)");
        assert_eq!(
            ok_statement("mut a char := 'f'"),
            "(declare mut a:char lit)"
        );
        assert_eq!(ok_statement("_ := f()"), "(declare _ (call f))");
        assert_eq!(ok_statement("(a, mut b) := x"), "(declare (a,mut b) x)");
        assert_eq!(ok_statement("a := b + 1"), "(declare a (+ b 1))");
        assert_eq!(ok_statement("m List<int> := x"), "(declare m:List<int> x)");
    }

    #[test]
    fn declaration_errors() {
        fails_statement("a :=", "`an expression`");
        fails_statement("a := 1 2", "newline or `;`");
        fails_statement("a int = 1", "expected");
    }

    #[test]
    fn visibility_on_a_local_is_a_fault_but_the_statement_still_parses() {
        let outcome = parse_statement("pub a := 1");
        assert_eq!(outcome.shown, "(declare pub a 1)");
        assert_eq!(outcome.faults.len(), 1);
        assert!(outcome.faults[0].contains("visibility"));
    }

    #[test]
    fn globals_must_be_const() {
        let global = |source: &str| {
            run(source, |parser| {
                declare(parser, DeclareScope::Global).map(|id| parser.show_statement(id))
            })
        };

        let Run { result, faults, .. } = global("const MAX u8 := 10");
        assert_eq!(result.unwrap_or_default(), "(declare const MAX:u8 10)");
        assert!(faults.is_empty());

        let Run { result, faults, .. } = global("pub const MAX := 10");
        assert_eq!(result.unwrap_or_default(), "(declare pub const MAX 10)");
        assert!(faults.is_empty());

        let Run { result, faults, .. } = global("mut g := 1");
        assert!(result.is_err());
        assert!(faults[0].kind.to_string().contains("cannot be `mut`"));

        let Run { result, faults, .. } = global("g := 1");
        assert!(result.is_err());
        assert!(faults[0].kind.to_string().contains("must be `const`"));
    }

    #[test]
    fn assignments() {
        assert_eq!(ok_statement("a = 1"), "(assign a 1)");
        assert_eq!(ok_statement("a.b = 1"), "(assign (. a b) 1)");
        assert_eq!(ok_statement("a[0] = 1"), "(assign (idx a 0) 1)");
        assert_eq!(ok_statement("*p = 3"), "(assign (deref p) 3)");
        assert_eq!(
            ok_statement("a.b[i].c = x + 1"),
            "(assign (. (idx (. a b) i) c) (+ x 1))"
        );
    }

    #[test]
    fn compound_assignments_share_the_place() {
        assert_eq!(ok_statement("a += 1"), "(assign a (+ a 1))");
        assert_eq!(ok_statement("a -= 1"), "(assign a (- a 1))");
        assert_eq!(ok_statement("a *= b + 1"), "(assign a (* a (+ b 1)))");
        assert_eq!(ok_statement("a /= 2"), "(assign a (/ a 2))");
        assert_eq!(ok_statement("a %= 2"), "(assign a (% a 2))");
        assert_eq!(ok_statement("a &= b"), "(assign a (& a b))");
        assert_eq!(ok_statement("a |= b"), "(assign a (| a b))");
        assert_eq!(ok_statement("a ^= b"), "(assign a (^ a b))");
        assert_eq!(ok_statement("a.b += 1"), "(assign (. a b) (+ (. a b) 1))");
    }

    #[test]
    fn assignment_errors() {
        fails_statement("1 = 2", "must be a variable");
        fails_statement("f(x) = 1", "must be a variable");
        fails_statement("a + b = 1", "must be a variable");
        fails_statement("a.b := 1", "`:=`");
        fails_statement("a =", "`an expression`");
    }

    #[test]
    fn return_statements() {
        assert_eq!(ok_statement("return"), "(return)");
        assert_eq!(ok_statement("return 1"), "(return 1)");
        assert_eq!(ok_statement("return a + 1"), "(return (+ a 1))");
        assert_eq!(ok_statement("return;"), "(return)");
        // the value must be on the same line
        let outcome = parse_statement("return\nx");
        assert_eq!(outcome.shown, "(return)");
        assert_eq!(outcome.left, "x");
        assert!(outcome.faults.is_empty());
    }

    #[test]
    fn expression_statements() {
        assert_eq!(ok_statement("f(1)"), "(expr (call f 1))");
        assert_eq!(ok_statement("x"), "(expr x)");
        assert_eq!(ok_statement("x;"), "(expr; x)");
        assert_eq!(ok_statement("a.m(1)"), "(expr (call m a 1))");
        fails_statement("a b", "newline or `;`");
    }

    #[test]
    fn break_and_continue() {
        assert_eq!(ok_statement("break"), "(expr Break)");
        assert_eq!(ok_statement("continue"), "(expr Continue)");
        assert_eq!(ok_statement("break;"), "(expr; Break)");
        fails_statement("break 1", "cannot carry a value");
    }

    #[test]
    fn a_statement_ends_at_a_newline_a_semicolon_or_a_closer() {
        let outcome = parse_statement("a\nb");
        assert_eq!(outcome.shown, "(expr a)");
        assert_eq!(outcome.left, "b");

        let outcome = parse_statement("a; b");
        assert_eq!(outcome.shown, "(expr; a)");
        assert_eq!(outcome.left, "b");

        let outcome = parse_statement("a }");
        assert_eq!(outcome.shown, "(expr a)");
        assert_eq!(outcome.left, "}");
    }

    #[test]
    fn blocks() {
        assert_eq!(ok_block("{ }"), "{}");
        assert_eq!(ok_block("{}"), "{}");
        assert_eq!(
            ok_block("{ a := 1\n b := 2 }"),
            "{(declare a 1) (declare b 2)}"
        );
        assert_eq!(
            ok_block("{ a := 1; b := 2 }"),
            "{(declare a 1) (declare b 2)}"
        );
        assert_eq!(
            ok_block("{\n a := 1\n\n b = a\n}"),
            "{(declare a 1) (assign b a)}"
        );
        // the last expression without `;` is the tail, with `;` it is a statement
        assert_eq!(ok_block("{ a + b }"), "{(expr (+ a b))}");
        assert_eq!(ok_block("{ print(a); }"), "{(expr; (call print a))}");
        assert_eq!(ok_block("{ a := 1\n a }"), "{(declare a 1) (expr a)}");
        assert_eq!(ok_block("{ return a + b }"), "{(return (+ a b))}");
    }

    #[test]
    fn empty_statements_are_faults() {
        let outcome = parse_block("{ a := 1;; }");
        assert_eq!(outcome.faults.len(), 1);
        assert!(outcome.faults[0].contains("empty statement"));
        assert_eq!(outcome.shown, "{(declare a 1)}");

        let outcome = parse_block("{ ; }");
        assert_eq!(outcome.faults.len(), 1);
        assert_eq!(outcome.shown, "{}");
    }

    #[test]
    fn a_fault_in_one_statement_does_not_hide_the_next() {
        let outcome = parse_block("{ a := 1 2\n b := 3 }");
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
        assert_eq!(outcome.shown, "{(declare b 3)}");
        assert_eq!(outcome.left, "");

        let outcome = parse_block("{ x := \n }\n");
        assert_eq!(outcome.faults.len(), 1);
    }

    #[test]
    fn a_fault_in_one_statement_does_not_change_how_later_ones_parse() {
        let outcome = parse_block("{ 1 = 2\n a := 1\n b = a }");
        assert_eq!(outcome.faults.len(), 1);
        assert_eq!(outcome.shown, "{(declare a 1) (assign b a)}");
    }

    #[test]
    fn several_faults_are_all_reported() {
        let outcome = parse_block("{ a := 1 2\n b := 3 4\n c := 5 }");
        assert_eq!(outcome.faults.len(), 2, "{:?}", outcome.faults);
        assert_eq!(outcome.shown, "{(declare c 5)}");
    }

    #[test]
    fn an_unclosed_block_is_one_fault() {
        let outcome = parse_block("{ a := 1");
        assert_eq!(outcome.shown, "<abort>");
        assert_eq!(outcome.faults.len(), 1);
    }

    #[test]
    fn nested_functions_are_statements() {
        assert_eq!(
            ok_block("{ inner(x int) int => x * 2\n inner(21) }"),
            "{(fn mut inner(x:int) int {(expr (* x 2))}) (expr (call inner 21))}"
        );
    }

    #[test]
    fn visibility_on_a_nested_function_is_a_fault_but_it_still_parses() {
        let outcome = parse_block("{ pub inner() {} }");
        assert_eq!(outcome.faults.len(), 1);
        assert!(outcome.faults[0].contains("visibility"));
        assert_eq!(outcome.shown, "{(fn pub mut inner() none {})}");
    }

    #[test]
    fn items_that_belong_at_the_top_level_are_faults_in_a_body() {
        for source in [
            "{ struct S(a int) }",
            "{ Data::f() {} }",
            "{ Data::{ f() {} } }",
            "{ import crate.a }",
        ] {
            let outcome = parse_block(source);
            assert_eq!(outcome.faults.len(), 1, "{source}: {:?}", outcome.faults);
            assert_eq!(outcome.shown, "{}", "{source}");
        }
    }

    #[test]
    fn finish_statement_distinguishes_the_ends() {
        let end = |source: &str| {
            run(source, |parser| {
                parser.cursor().bump();
                finish_statement(parser.cursor())
            })
        };

        assert_eq!(end("a;").result, Ok(true));
        assert_eq!(end("a\nb").result, Ok(false));
        assert_eq!(end("a }").result, Ok(false));
        assert_eq!(end("a").result, Ok(false));
        assert!(end("a b").result.is_err());
        assert_eq!(end("a b").faults.len(), 1);
    }

    #[test]
    fn statement_lists_always_end() {
        for source in [
            "} ) ] ( {",
            "a\nb\nc",
            ") ) )\n} }",
            "( ( (",
            ";;;;",
            "a ; ; b\n; c",
            "1 = 2 = 3",
            ":= := :=",
            "return return return",
            "pub pub pub",
            "a := := 1",
        ] {
            for scope in [Scope::File, Scope::Block] {
                let Run { left, .. } = run(source, |parser| {
                    let _ = statement_list(parser, scope);
                    // a block scope stops at `}`: the caller consumes it
                    while parser.cursor().at_symbol(Symbol::CurlyClose) {
                        parser.cursor().bump();
                        let _ = statement_list(parser, scope);
                    }
                });
                assert_eq!(left, "", "{source} {scope:?}");
            }
        }
    }

    #[test]
    fn every_prefix_of_a_body_terminates() {
        let source = "{ pub a := 1\n inner(x int) int => x\n a.b[0] += f(1, c: 2)\n return a\n b := (c, d)\n }";
        for end in 0..=source.len() {
            let _ = run(&source[..end], |parser| block(parser).is_ok());
        }
    }

    #[test]
    fn depth_is_restored_after_a_block() {
        let Run { result, .. } = run("{ a := 1\n inner() { b := 2 } }", |parser| {
            let ok = block(parser).is_ok();
            (ok, parser.depth().level())
        });
        assert_eq!(result, (true, 0));
    }
}
