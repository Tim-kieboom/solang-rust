//! Pure lookahead: what starts here? (GRAMMAR section 6 and 5.2)
//!
//! The one file that contains the ambiguous grammar. Nothing here consumes a token, records a fault or
//! allocates (the cursor position never moves; lookahead only fills its buffer), so a construct either
//! starts, and then its errors are real errors, or it does not and a different production runs.

use ast::Fault;
use tokenizer::{
    Cursor,
    token::{Token, TokenKind, keyword::Keyword, symbol::Symbol},
};

/// Longest `<`..`>` scan, so a long run of identifiers can never make the scan expensive.
const MAX_ANGLE_SCAN: usize = 64;

type FaultCursor<'src, 'a> = Cursor<'src, 'a, Fault>;

/// What the statement at the current token is. Modifiers, visibility and attributes are skipped to decide;
/// the production itself parses them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementStart {
    /// A statement keyword decides: `if for match return break continue import struct union enum trait`.
    Keyword(Keyword),
    /// `[mod] pattern [type] ':=' expr`, including `a :=`, `a int :=`, `v (int, int) :=`, `(a, b) :=`.
    /// At file level this is a global (the parser knows the context).
    Declare,
    /// `name [<generics>] ( ... ) [type] [where ..] ( { | => )`
    Function,
    /// `type :: name (`
    Method,
    /// `type :: {`
    MethodBlock,
    /// `type :: This . (`
    Cast,
    /// Anything else: an expression; if an assign operator follows, the parser turns it into an assignment.
    Expression,
}

/// Decides what starts at the current token (GRAMMAR 6, rules 1-6). Consumes nothing.
pub fn statement_start(cursor: &mut FaultCursor) -> StatementStart {
    let Some(mut i) = skip_prefix(cursor) else {
        return StatementStart::Expression;
    };

    if let TokenKind::Keyword(keyword) = cursor.nth(i).kind {
        return match keyword {
            Keyword::If
            | Keyword::For
            | Keyword::Match
            | Keyword::Return
            | Keyword::Break
            | Keyword::Continue
            | Keyword::Import
            | Keyword::Struct
            | Keyword::Union
            | Keyword::Enum
            | Keyword::Trait => StatementStart::Keyword(keyword),
            _ => StatementStart::Expression,
        };
    }

    // rule 4: `type :: ...`
    if let Some(after) = skip_type(cursor, i)
        && is_symbol(cursor, after, Symbol::ColonColon)
    {
        return method_kind(cursor, after + 1);
    }

    // `(a, b) := ...`
    if is_symbol(cursor, i, Symbol::RoundOpen) {
        return match cursor.matching_close_from(i) {
            Some(close) if is_symbol(cursor, close + 1, Symbol::Declare) => StatementStart::Declare,
            _ => StatementStart::Expression,
        };
    }

    if !matches!(cursor.nth(i).kind, TokenKind::Ident(_)) {
        return StatementStart::Expression;
    }

    // rule 3: `IDENT :=`
    i += 1;
    if is_symbol(cursor, i, Symbol::Declare) {
        return StatementStart::Declare;
    }

    // rule 5: `IDENT [<generics>] ( ... )`
    if is_symbol(cursor, i, Symbol::RoundOpen) {
        return after_parens(cursor, i);
    }

    if is_symbol(cursor, i, Symbol::Lesser) && touches_previous(cursor, i) {
        // a generic function definition (`add<T: Display>(..)`), a generic call, or a comparison
        return match scan_angle(cursor, i, true) {
            Some(close)
                if is_symbol(cursor, close + 1, Symbol::RoundOpen)
                    && touches_previous(cursor, close + 1) =>
            {
                after_parens(cursor, close + 1)
            }
            _ => StatementStart::Expression,
        };
    }

    // rule 2: `IDENT type :=`; the `:=` confirms it, so `a & b` and `a [0]` stay expressions
    if let Some(after) = skip_type(cursor, i)
        && is_symbol(cursor, after, Symbol::Declare)
    {
        return StatementStart::Declare;
    }

    StatementStart::Expression
}

/// After `type ::`: a method, a method block or a cast definition. `i` is the token after `::`.
fn method_kind(cursor: &mut FaultCursor, i: usize) -> StatementStart {
    if is_symbol(cursor, i, Symbol::CurlyOpen) {
        return StatementStart::MethodBlock;
    }

    let is_this_type =
        matches!(&cursor.nth(i).kind, TokenKind::Ident(ident) if ident.as_str() == "This");
    if is_this_type && is_symbol(cursor, i + 1, Symbol::Dot) {
        return StatementStart::Cast;
    }

    StatementStart::Method
}

/// `IDENT ( ... )` with `open` the index of the `(`: a declare with a tuple type, a function definition,
/// or a call (rule 5). Looks at the token after the matching `)`.
fn after_parens(cursor: &mut FaultCursor, open: usize) -> StatementStart {
    let Some(close) = cursor.matching_close_from(open) else {
        return StatementStart::Expression;
    };

    let next = close + 1;
    if is_symbol(cursor, next, Symbol::Declare) {
        return StatementStart::Declare;
    }

    // a body or a return type must start on the same line, otherwise it is the next statement
    if cursor.nth(next).nl_before {
        return StatementStart::Expression;
    }

    let is_body =
        is_symbol(cursor, next, Symbol::CurlyOpen) || is_symbol(cursor, next, Symbol::Arrow);
    let is_where = matches!(cursor.nth(next).kind, TokenKind::Keyword(Keyword::Where));
    if is_body || is_where || skip_type(cursor, next).is_some() {
        return StatementStart::Function;
    }

    StatementStart::Expression
}

/// Whether `<` at the current token opens type arguments in **expression** position (GRAMMAR 5.2). Call it
/// with the identifier already consumed and the current token being the `<`.
///
/// All of: the `<` touches the identifier, the balanced `>` is found with only type-like tokens between,
/// and that `>` touches a following `(`, `{` or `.`. Otherwise `<` is the comparison operator.
pub fn generic_args_follow(cursor: &mut FaultCursor) -> bool {
    if !cursor.at_symbol(Symbol::Lesser) || !cursor.touches_prev() {
        return false;
    }

    let Some(close) = scan_angle(cursor, 0, false) else {
        return false;
    };

    let next = close + 1;
    let continues = is_symbol(cursor, next, Symbol::RoundOpen)
        || is_symbol(cursor, next, Symbol::CurlyOpen)
        || is_symbol(cursor, next, Symbol::Dot);

    continues && touches_previous(cursor, next)
}

/// Skips attributes, visibility and modifiers. Returns the index of the first token after them, or `None`
/// for a malformed attribute (the statement is then an expression statement and the parser reports it).
fn skip_prefix(cursor: &mut FaultCursor) -> Option<usize> {
    let mut i = 0;
    loop {
        match cursor.nth(i).kind {
            TokenKind::Symbol(Symbol::Hash) => {
                if !is_symbol(cursor, i + 1, Symbol::SquareOpen) {
                    return None;
                }

                i = cursor.matching_close_from(i + 1)? + 1;
            }
            TokenKind::Keyword(Keyword::Pub) => {
                i += 1;
                // `pub(crate)` / `pub(super)`
                let restricted = is_symbol(cursor, i, Symbol::RoundOpen)
                    && is_symbol(cursor, i + 2, Symbol::RoundClose)
                    && match &cursor.nth(i + 1).kind {
                        TokenKind::Keyword(Keyword::Crate) => true,
                        TokenKind::Ident(ident) => &*ident.str == "super",
                        _ => false,
                    };

                if restricted {
                    i += 3;
                }
            }
            TokenKind::Keyword(Keyword::Mut | Keyword::Const) => i += 1,
            _ => return Some(i),
        }
    }
}

/// Index of the token after the type starting at lookahead index `i`, without parsing it.
/// `None` when no type starts there.
fn skip_type(cursor: &mut FaultCursor, mut i: usize) -> Option<usize> {
    loop {
        match &cursor.nth(i).kind {
            TokenKind::InternalType(_) => return Some(i + 1),
            TokenKind::Ident(_) => {
                // type position: spacing inside the arguments is free
                if is_symbol(cursor, i + 1, Symbol::Lesser) {
                    let close = scan_angle(cursor, i + 1, false)?;
                    return Some(close + 1);
                }
                return Some(i + 1);
            }
            TokenKind::Symbol(Symbol::And) => {
                i += 1;
                if matches!(cursor.nth(i).kind, TokenKind::Keyword(Keyword::Mut)) {
                    i += 1;
                }
            }
            TokenKind::Symbol(Symbol::Mul) => i += 1,
            TokenKind::Symbol(Symbol::RoundOpen) => {
                return Some(cursor.matching_close_from(i)? + 1);
            }
            // `[3]int`, `[]int`, `[&]int`, `[dyn]int`: skip the brackets, then the element type
            TokenKind::Symbol(Symbol::SquareOpen) => i = cursor.matching_close_from(i)? + 1,
            _ => return None,
        }
    }
}

/// For the `<` at lookahead index `open`, the index of the token that closes it (`>`, or `>>` counted as two
/// closers). Only type-like tokens may sit between; with `bounds` also `:` and `+` (generic definitions,
/// `<T: Display + Clone>`).
fn scan_angle(cursor: &mut FaultCursor, open: usize, bounds: bool) -> Option<usize> {
    let mut depth = 0usize;
    for i in open..open + MAX_ANGLE_SCAN {
        match &cursor.nth(i).kind {
            TokenKind::Symbol(Symbol::Lesser) => depth += 1,
            TokenKind::Symbol(Symbol::Greater) => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            TokenKind::Symbol(Symbol::ShiftRight) => {
                // `>>` closes two levels; closing more than are open is not a type
                if depth < 2 {
                    return None;
                }
                depth -= 2;
                if depth == 0 {
                    return Some(i);
                }
            }
            TokenKind::Ident(_)
            | TokenKind::InternalType(_)
            | TokenKind::Literal(tokenizer::token::Literal::Uint(_))
            | TokenKind::Keyword(Keyword::Mut)
            | TokenKind::Symbol(
                Symbol::Comma
                | Symbol::And
                | Symbol::Mul
                | Symbol::RoundOpen
                | Symbol::RoundClose
                | Symbol::SquareOpen
                | Symbol::SquareClose,
            ) => {}
            TokenKind::Symbol(Symbol::Colon | Symbol::Add) if bounds => {}
            _ => return None,
        }
    }

    None
}

fn is_symbol(cursor: &mut FaultCursor, i: usize, symbol: Symbol) -> bool {
    matches!(&cursor.nth(i).kind, TokenKind::Symbol(s) if *s == symbol)
}

/// Token `i` starts exactly where token `i - 1` ends.
fn touches_previous(cursor: &mut FaultCursor, i: usize) -> bool {
    if i == 0 {
        return cursor.touches_prev();
    }

    let prev: Token = cursor.nth(i - 1).clone();
    cursor.nth(i).touches(&prev)
}

#[cfg(test)]
mod tests {
    use super::*;
    use utils::{collections::shared_str::SharedStrFactory, span::FileId};

    fn with<R>(src: &str, f: impl FnOnce(&mut FaultCursor) -> R) -> R {
        let mut factory = SharedStrFactory::new();
        let mut faults: Vec<Fault> = vec![];
        let mut cursor = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
        f(&mut cursor)
    }

    fn start(src: &str) -> StatementStart {
        with(src, |c| {
            let pos = c.position();
            let result = statement_start(c);
            assert_eq!(c.position(), pos, "classification must not consume: {src}");
            result
        })
    }

    /// Consumes the leading identifier, then asks about the generic `<` (the parser's situation).
    fn generics(src: &str) -> bool {
        with(src, |c| {
            c.bump();
            let pos = c.position();
            let result = generic_args_follow(c);
            assert_eq!(c.position(), pos);
            result
        })
    }

    use StatementStart::*;

    #[test]
    fn keywords_decide() {
        assert_eq!(start("if x { }"), Keyword(super::Keyword::If));
        assert_eq!(start("for x in y { }"), Keyword(super::Keyword::For));
        assert_eq!(start("match x { }"), Keyword(super::Keyword::Match));
        assert_eq!(start("return 1"), Keyword(super::Keyword::Return));
        assert_eq!(start("break"), Keyword(super::Keyword::Break));
        assert_eq!(start("continue"), Keyword(super::Keyword::Continue));
        assert_eq!(start("import crate.a"), Keyword(super::Keyword::Import));
        assert_eq!(start("struct Data(a int)"), Keyword(super::Keyword::Struct));
        assert_eq!(start("union U(A)"), Keyword(super::Keyword::Union));
        assert_eq!(start("enum E(A)"), Keyword(super::Keyword::Enum));
        assert_eq!(start("trait T { }"), Keyword(super::Keyword::Trait));
        assert_eq!(
            start("pub struct Data(a int)"),
            Keyword(super::Keyword::Struct)
        );
    }

    #[test]
    fn declares() {
        for src in [
            "a := 1",
            "_ := f()",
            "mut a := 1",
            "const a := 1",
            "a int := 1",
            "mut a char := 'f'",
            "const a u8 := 1",
            "p &mut int := &mut x",
            "p &int := &x",
            "p *int := x",
            "a [_]int := [1, 2]",
            "a [3]int := x",
            "a []int := x",
            "d [dyn]int := x",
            "s [&]int := x",
            "m List<int> := x",
            "m Map<str, List<int>> := x",
            "var (int, int) := .(1, 2)",
            "n (id int, name str) := x",
            "(a, b) := x",
            "(a, mut b) := x",
            "pub const MAX u8 := 10",
            "pub(crate) const MAX := 10",
        ] {
            assert_eq!(start(src), Declare, "{src}");
        }
    }

    #[test]
    fn functions() {
        for src in [
            "add(a int, b int) int { a + b }",
            "add(a int, b int) int => a + b",
            "const add(a int, b int) int => a + b",
            "mut add(a int) int => a",
            "pub(crate) const add(a int) int => a",
            "add() {}",
            "add() => 1",
            "greet(name str, loud bool = false) { }",
            "add<T>(a T) T where T: Display => a",
            "add<T: Display + Clone>(a T) T => a",
            "add<T, U>(a T, b U) {}",
            "f(x) &int { }",
            "f(x) [3]int { }",
            "f(x) (int, int) { }",
            "f(x) List<int> { }",
            "f(x) where T: Trait { }",
            "add(a int) int",
            "#[inline] add() {}",
            "#[inline]\npub add() {}",
        ] {
            assert_eq!(start(src), Function, "{src}");
        }
    }

    #[test]
    fn calls_are_expressions() {
        for src in [
            "add(1, 2)",
            "add(1, 2).x",
            "add(1, 2) + 1",
            "add(1, 2)\nnext",
            "add(1, 2);",
            "add(1,\n 2)",
            "parse<int>(\"1\")",
            "pair<int, str>(1, \"a\")",
            "List<int>.new()",
            "Point<int>{x: 1}",
            "add(a)\n{ x }",
            "add(a)\nint",
        ] {
            assert_eq!(start(src), Expression, "{src}");
        }
    }

    #[test]
    fn comparisons_and_assigns_are_expressions() {
        for src in [
            "a < b",
            "a < b && c > d",
            "a<b",
            "a <int>(1)",
            "a = 1",
            "a += 1",
            "a.b = 1",
            "a[0] = 1",
            "a [0] = 1",
            "*p = 3",
            "a & b",
            "a * b",
            "1 + 2",
            "-1",
            "x",
            "this.x",
            "int.('a')",
            ".(1, 2)",
            "(a + b) * c",
            "(a, b)",
            "{ x }",
        ] {
            assert_eq!(start(src), Expression, "{src}");
        }
    }

    #[test]
    fn methods_casts_and_method_blocks() {
        assert_eq!(start("u8::max() u8 => 255"), Method);
        assert_eq!(start("Data::value(&this) int => this.value"), Method);
        assert_eq!(start("Data::set(&mut this, v int) { }"), Method);
        assert_eq!(start("pub Data::value(&this) int => 1"), Method);
        assert_eq!(start("const Data::f() => 1"), Method);
        assert_eq!(start("List<int>::len(&this) int => 1"), Method);
        assert_eq!(start("&Data::f() {}"), Method);
        assert_eq!(start("Data::{ value(&this) int => 1 }"), MethodBlock);
        assert_eq!(start("Data::{\n a() {}\n}"), MethodBlock);
        assert_eq!(start("Data::This.(name str) => This{name, ..}"), Cast);
        assert_eq!(start("pub Data::This.(x int) => 1"), Cast);
    }

    #[test]
    fn prefix_without_a_following_statement_is_not_misread() {
        assert_eq!(start("pub"), Expression);
        assert_eq!(start("mut"), Expression);
        assert_eq!(start("#"), Expression);
        assert_eq!(start("#[a"), Expression);
        assert_eq!(start(""), Expression);
    }

    #[test]
    fn unbalanced_input_is_an_expression_not_a_hang() {
        for src in ["add(a, b", "add<T", "(a, b", "x [", "x &", "a <"] {
            assert_eq!(start(src), Expression, "{src}");
        }
    }

    #[test]
    fn generics_in_expressions_follow_the_tight_rule() {
        // ok: tight `<`, balanced `>`, tight `(` `{` `.`
        for src in [
            "f<int>(1)",
            "pair<int, str>(1, \"a\")",
            "List<int>.new()",
            "Point<int>{x: 1}",
            "Map<str, List<int>>.new()",
            "f< int >(1)",
            "f<&int>(1)",
            "f<[3]int>(1)",
            "f<(int, str)>(1)",
            "f<_>(1)",
            "f<&mut int>(1)",
            "f<List<int>>(1)",
        ] {
            assert!(generics(src), "{src}");
        }
    }

    #[test]
    fn comparisons_are_not_generics() {
        for src in [
            "f <int>(1)", // `<` does not touch `f`
            "f<int> (1)", // `>` does not touch `(`
            "f<int>",     // nothing after
            "f<int>x",    // not `(` `{` `.`
            "a < b",
            "a < b && c > d",
            "a<b && c>(d)", // `&&` is not type-like
            "a<b",          // never closed
            "a<b>",         //
            "a<1 + 2>(c)",  // `+` is not type-like
            "a<b>>(c)",     // `>>` closes more than are open
            "a < b > (c)",
        ] {
            assert!(!generics(src), "{src}");
        }
    }

    #[test]
    fn the_documented_unspaced_ambiguity_reads_as_a_generic_call() {
        // GRAMMAR 5.2: `f(a<b, c>(d))` - the inner `a<b, c>(d)` is a generic call
        with("f(a<b, c>(d))", |c| {
            c.bump(); // f
            c.bump(); // (
            c.bump(); // a
            assert!(generic_args_follow(c));
        });
        // with spaces it is two comparisons
        with("f(a < b, c > (d))", |c| {
            c.bump();
            c.bump();
            c.bump();
            assert!(!generic_args_follow(c));
        });
    }

    #[test]
    fn generics_scan_is_bounded() {
        let long = format!("a<{}>(x)", vec!["b"; 200].join(","));
        assert!(!generics(&long));
    }

    #[test]
    fn generics_without_a_current_less_is_false() {
        with("a + b", |c| {
            c.bump();
            assert!(!generic_args_follow(c));
        });
        with("<int>(1)", |c| assert!(!generic_args_follow(c)));
    }

    #[test]
    fn classification_never_moves_the_cursor_on_any_prefix() {
        let src = "pub(crate) const add<T: Display>(a T, b Map<str, [3]int>) &int where T: X => a";
        let tokens = with(src, |c| {
            let mut n = 0;
            while !c.at_endfile() {
                c.bump();
                n += 1;
            }
            n
        });
        // every prefix of the token stream (cut by bytes at char boundaries) must classify without panic
        for end in 0..=src.len() {
            let prefix = &src[..end];
            let _ = start(prefix);
        }
        assert!(tokens > 10);
    }
}
