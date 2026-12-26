mod match_expression;

use crate::FaultTag;
use crate::tests::{Run, run, show};
use crate::{Fault, HasCursor, expression::*};
use ast::{AssignOperator, BinaryOperatorKind};

/// Parses `src` as an expression: the s-expression, what is left, and the fault messages.
fn parse(src: &str) -> (String, String, Vec<FaultTag>) {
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

fn messages(fault: &Fault) -> FaultTag {
    fault.kind.tag()
}

/// Parses `src` expecting no fault and nothing left over.
fn ok(src: &str) -> String {
    let (shown, left, faults) = parse(src);
    assert!(faults.is_empty(), "{src}: {faults:?}");
    assert_eq!(left, "", "{src}");
    shown
}

/// Parses `src` expecting an `Abort` and exactly one fault of the kind `kind`.
fn fails(src: &str, kind: FaultTag) {
    let (shown, _, faults) = parse(src);
    assert_eq!(shown, "<abort>", "{src}");
    assert_eq!(faults.len(), 1, "{src}: {faults:?}");
    assert!(faults[0] == kind, "{src}: {faults:?}");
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
    fails("a < b < c", FaultTag::ChainedOperator);
    fails("a == b == c", FaultTag::ChainedOperator);
    fails("a < b == c", FaultTag::ChainedOperator);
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
    fails("-9223372036854775809", FaultTag::LiteralOutOfRange);
    fails("-18446744073709551615", FaultTag::LiteralOutOfRange);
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
    assert!(faults[0] == FaultTag::PositionalAfterNamed);
    // missing comma, and a newline before the closer without a trailing comma
    let (_, _, faults) = parse("f(1 2)");
    assert_eq!(faults, [FaultTag::ExpectedOneOfTokens]);
    let (_, _, faults) = parse("f(\n 1,\n 2\n)");
    assert_eq!(faults, [FaultTag::NewlineBeforeCloser]);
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
fn a_paren_on_a_new_line_starts_a_tuple_not_a_call() {
    // a newline is a terminator before `(`, so a tuple may start a line (GRAMMAR 5.7)
    let (shown, left, faults) = parse("a\n(1, 2)");
    assert_eq!(shown, "a");
    assert_eq!(left, "( 1 , 2 )");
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
    fails("a..b..c", FaultTag::ChainedRange);
    fails("1..=", FaultTag::InclusiveRangeWithoutEnd);
    fails("..=", FaultTag::InclusiveRangeWithoutEnd);
    fails("a[]", FaultTag::EmptyIndex);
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
    fails("", FaultTag::ExpectedExactToken);
    fails("+", FaultTag::ExpectedExactToken);
    let (_, _, faults) = parse("a +");
    assert_eq!(faults, [FaultTag::ExpectedExactToken]);
    let (_, _, faults) = parse("-");
    assert_eq!(faults, [FaultTag::ExpectedExactToken]);
    let (_, _, faults) = parse("a.");
    assert_eq!(faults.len(), 0); // `a` then a dangling `.` is left for the caller
    let (_, _, faults) = parse("(a");
    assert_eq!(faults, [FaultTag::ExpectedExactToken]);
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
        Some(AssignOperator::Assign)
    );
    assert_eq!(
        assign_operator(&S(Symbol::AddAssign)),
        Some(AssignOperator::Add)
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
        "1", "a", "true", "this", "if", "(", "[", "-", "!", "&", "*", ".", "int", "crate", "extern",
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
                    .any(|f| f.kind.tag() == FaultTag::NestedTooDeeply)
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

#[test]
fn is_tests_a_pattern() {
    assert_eq!(ok("x is .DivByZero"), "(is x .DivByZero)");
    assert_eq!(ok("x is Some(v)"), "(is x Some(v))");
    assert_eq!(
        ok("t is .Ident(_) | .Keyword(_)"),
        "(is t .Ident(_) | .Keyword(_))"
    );
    assert_eq!(ok("x is not .Ident(_)"), "(is-not x .Ident(_))");
    assert_eq!(
        ok("a is Some(_) && b is None"),
        "(&& (is a Some(_)) (is b None))"
    );
    assert_eq!(
        ok("f() is .WrongArgCount(expected: 1, found: 2, ..)"),
        "(is (call f) .WrongArgCount(expected: 1, found: 2, ..))"
    );
    assert_eq!(ok("a + 1 is n @ 3..=9"), "(is (+ a 1) n @ 3..=9)");
}

#[test]
fn is_does_not_chain_with_comparisons() {
    fails("a is None is None", FaultTag::ChainedOperator);
}

#[test]
fn a_named_argument_without_a_value_takes_the_variable() {
    assert_eq!(ok("This(src:, pos: 0)"), "(call This src:src pos:0)");
}

#[test]
fn a_trailing_rest_argument_follows_named_ones() {
    // `Data(text:, value: 2, ..)`: the left-out fields take their defaults (GRAMMAR 5.7)
    assert_eq!(ok("This(email:, ..)"), "(call This email:email (.. _ _))");
    assert_eq!(ok("Data(a: 1, b: 2, ..)"), "(call Data a:1 b:2 (.. _ _))");
    // the `..` closes the list: no `,` is asked for before the `)` on the next line
    assert_eq!(ok("This(\n a:,\n ..\n)"), "(call This a:a (.. _ _))");
    let (_, _, faults) = parse("Data(a: 1, 2)");
    assert!(faults[0] == FaultTag::PositionalAfterNamed, "{faults:?}");
}

#[test]
fn a_struct_update_takes_the_other_fields_from_a_value() {
    // review P5, GRAMMAR 5.7 and 5.36: `..base` is the last argument
    assert_eq!(
        ok("Data(text:, ..other)"),
        "(call Data text:text (.. _ other))"
    );
    assert_eq!(
        ok("Data(a: 1, ..base.copy)"),
        "(call Data a:1 (.. _ (copy base)))"
    );
    let (_, _, faults) = parse("Data(a: 1, ..other)");
    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_struct_update_is_last_and_single() {
    // review P5: `Data(a: 1, .., b: 2)` was accepted
    for src in [
        "Data(a: 1, .., b: 2)",
        "Data(a: 1, ..other, b: 2)",
        "Data(a: 1, .., ..other)",
        "Data(a: 1, ..other, ..more)",
    ] {
        let (_, _, faults) = parse(src);
        assert_eq!(faults, [FaultTag::UpdateNotLast], "{src}");
    }
}

#[test]
fn overflow_operators_bind_like_their_base_operator() {
    assert_eq!(ok("a +% b *% c"), "(+% a (*% b c))");
    assert_eq!(ok("a +| b -| c"), "(-| (+| a b) c)");
    assert_eq!(ok("a +? b == c"), "(== (+? a b) c)");
    assert_eq!(ok("a /? b %? c"), "(%? (/? a b) c)");
    assert_eq!(ok("a * b +? c"), "(+? (* a b) c)");
}

#[test]
fn overflow_assignments_are_assign_operators() {
    for (symbol, operator) in [
        (Symbol::AddWrapAssign, AssignOperator::AddWrap),
        (Symbol::SubWrapAssign, AssignOperator::SubWrap),
        (Symbol::MulWrapAssign, AssignOperator::MulWrap),
        (Symbol::AddSatAssign, AssignOperator::AddSat),
        (Symbol::SubSatAssign, AssignOperator::SubSat),
        (Symbol::MulSatAssign, AssignOperator::MulSat),
    ] {
        assert_eq!(
            assign_operator(&tokenizer::token::TokenKind::Symbol(symbol)),
            Some(operator)
        );
    }
}

#[test]
fn implies_is_right_associative_and_below_or() {
    assert_eq!(ok("a implies b implies c"), "(implies a (implies b c))");
    assert_eq!(ok("a || b implies c && d"), "(implies (|| a b) (&& c d))");
    assert_eq!(
        ok("a is Some(_) implies b == c"),
        "(implies (is a Some(_)) (== b c))"
    );
    // a line may start with it, like `&&`
    assert_eq!(ok("a\n  implies b"), "(implies a b)");
}
