//! Pure lookahead: what starts here? (GRAMMAR section 6 and 5.2)
//!
//! The one file that contains the ambiguous grammar. Nothing here consumes a token, records a fault or
//! allocates (the cursor position never moves; lookahead only fills its buffer), so a construct either
//! starts, and then its errors are real errors, or it does not and a different production runs.

use crate::FaultCursor;
use crate::ty::starts_type;

use super::cast_starts_at;
use tokenizer::token::{TokenKind, keyword::Keyword, symbol::Symbol};

/// What the statement at the current token is. Modifiers, visibility and attributes are skipped to decide;
/// the production itself parses them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatementStart {
    /// A statement keyword decides: `if for match return break continue import struct enum trait`.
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
pub(crate) fn statement_start(cursor: &mut FaultCursor) -> StatementStart {
    let Some(i) = skip_prefix(cursor) else {
        return StatementStart::Expression;
    };

    // `crate.a.T::name` is a method head, not an expression (rule 4)
    let rooted = matches!(
        cursor.nth(i).kind,
        TokenKind::Keyword(Keyword::Crate | Keyword::Extern)
    ) && is_symbol(cursor, i + 1, Symbol::Dot);
    if let TokenKind::Keyword(keyword) = cursor.nth(i).kind
        && !rooted
    {
        // `extern "C"` is a block; `extern.name` is a path, the start of an expression
        if keyword == Keyword::Extern && matches!(cursor.nth(i + 1).kind, TokenKind::Literal(_)) {
            return StatementStart::Keyword(keyword);
        }
        return keyword_start(keyword);
    }

    // rule 4: `type :: ...`
    if let Some(after) = skip_type(cursor, i)
        && is_symbol(cursor, after, Symbol::ColonColon)
    {
        return method_kind(cursor, after + 1);
    }

    // rule 7: a leading `{` is always a block
    if is_symbol(cursor, i, Symbol::CurlyOpen) {
        return StatementStart::Expression;
    }

    if is_symbol(cursor, i, Symbol::RoundOpen) {
        return tuple_start(cursor, i);
    }

    if !matches!(&cursor.nth(i).kind, TokenKind::Ident(_)) {
        return StatementStart::Expression;
    }

    name_start(cursor, i + 1)
}

/// A statement keyword starts its own statement; any other keyword starts an expression.
fn keyword_start(keyword: Keyword) -> StatementStart {
    match keyword {
        Keyword::If
        | Keyword::For
        | Keyword::Match
        | Keyword::Return
        | Keyword::Break
        | Keyword::Continue
        | Keyword::Import
        | Keyword::Struct
        | Keyword::Enum
        | Keyword::Trait
        | Keyword::Type => StatementStart::Keyword(keyword),
        _ => StatementStart::Expression,
    }
}

/// `(a, b) := ...` and `(id:, name:) := ...` are declarations; any other `(` starts an expression. `open` is
/// the index of the bracket.
fn tuple_start(cursor: &mut FaultCursor, open: usize) -> StatementStart {
    match cursor.matching_close_from(open) {
        Some(close) if is_symbol(cursor, close + 1, Symbol::Declare) => StatementStart::Declare,
        _ => StatementStart::Expression,
    }
}

/// After a leading identifier; `i` is the token after it (rules 2, 3 and 5).
fn name_start(cursor: &mut FaultCursor, i: usize) -> StatementStart {
    // rule 3: `IDENT :=`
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
    if is_symbol(cursor, i, Symbol::CurlyOpen)
        || matches!(
            cursor.nth(i).kind,
            TokenKind::Keyword(Keyword::Impl | Keyword::Where)
        )
    {
        return StatementStart::MethodBlock;
    }

    if cast_starts_at(cursor, i) {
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
    if is_body || is_where || type_then_body(cursor, next) {
        return StatementStart::Function;
    }

    StatementStart::Expression
}

/// Whether a return type starts at `i` and the line is a function: a signature may end after its type
/// (`add(a int) int`), except when the type starts with `*` or `&`. Those are binary operators too, so
/// `f(x) * y` is a call and needs a body (`{`, `=>`), a `where` or a contract clause after the type.
fn type_then_body(cursor: &mut FaultCursor, i: usize) -> bool {
    let Some(after) = skip_type(cursor, i) else {
        return false;
    };

    let ambiguous = matches!(
        cursor.nth(i).kind,
        TokenKind::Symbol(Symbol::Mul | Symbol::And | Symbol::LogicalAnd | Symbol::Pow)
    );
    if !ambiguous {
        return true;
    }

    if is_symbol(cursor, after, Symbol::CurlyOpen) || is_symbol(cursor, after, Symbol::Arrow) {
        return true;
    }

    match &cursor.nth(after).kind {
        TokenKind::Keyword(Keyword::Where) => true,
        TokenKind::Ident(name) => matches!(name.as_str(), "requires" | "ensures"),
        _ => false,
    }
}

/// Whether `<` at the current token opens type arguments in **expression** position (GRAMMAR 5.2). Call it
/// with the identifier already consumed and the current token being the `<`.
///
/// All of: the `<` touches the identifier, the balanced `>` is found with only type-like tokens between,
/// and that `>` touches a following `(`, `{` or `.`. Otherwise `<` is the comparison operator.
pub(crate) fn generic_args_follow(cursor: &mut FaultCursor) -> bool {
    if !cursor.at_symbol(Symbol::Lesser) || !cursor.touches_prev() {
        return false;
    }

    let Some(close) = scan_angle(cursor, 0, false) else {
        return false;
    };

    let next = close + 1;
    // `{` stays while the old struct literal `Wrapper<int>{ value: 1 }` does (the `simple` fixture uses it)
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
        if is_shared_word(cursor, i) {
            i += 1;
            continue;
        }

        match cursor.nth(i).kind {
            TokenKind::Symbol(Symbol::Hash) => {
                if !is_symbol(cursor, i + 1, Symbol::SquareOpen) {
                    return None;
                }

                i = cursor.matching_close_from(i + 1)? + 1;
            }
            TokenKind::Keyword(Keyword::Pub) => {
                i += 1;
                // `pub(crate)` / `pub(this)`
                let restricted = is_symbol(cursor, i, Symbol::RoundOpen)
                    && is_symbol(cursor, i + 2, Symbol::RoundClose)
                    && matches!(
                        &cursor.nth(i + 1).kind,
                        TokenKind::Keyword(Keyword::Crate | Keyword::This)
                    );

                if restricted {
                    i += 3;
                }
            }
            TokenKind::Keyword(Keyword::Mut | Keyword::Const) => i += 1,
            // `unsafe name(..)`; `unsafe {` is an expression (GRAMMAR 5.12)
            TokenKind::Keyword(Keyword::Unsafe) => {
                if is_symbol(cursor, i + 1, Symbol::CurlyOpen) {
                    return Some(i);
                }

                i += 1;
            }
            // `async name(..)`; `async Fn{..}` is classified as an expression after the prefix
            TokenKind::Keyword(Keyword::Async) => i += 1,
            _ => return Some(i),
        }
    }
}

/// `shared` in front of `struct` or `enum` (gol): a contextual word, an ordinary name anywhere else.
fn is_shared_word(cursor: &mut FaultCursor, i: usize) -> bool {
    matches!(&cursor.nth(i).kind, TokenKind::Ident(word) if word.as_str() == "shared")
        && matches!(
            cursor.nth(i + 1).kind,
            TokenKind::Keyword(Keyword::Struct | Keyword::Enum)
        )
}

/// Index of the token after the type starting at lookahead index `i`, without parsing it.
/// `None` when no type starts there.
pub(crate) fn skip_type(cursor: &mut FaultCursor, mut i: usize) -> Option<usize> {
    loop {
        match &cursor.nth(i).kind {
            TokenKind::InternalType(_) => return Some(i + 1),
            // `crate.a.T`, `crate.this.T`, `extern.name.T`
            TokenKind::Keyword(Keyword::Crate | Keyword::Extern) => {
                if !is_symbol(cursor, i + 1, Symbol::Dot) {
                    return None;
                }
                let this = matches!(cursor.nth(i + 2).kind, TokenKind::Keyword(Keyword::This));
                let name = if this { i + 4 } else { i + 2 };
                return skip_named_type(cursor, name);
            }
            TokenKind::Ident(_) => {
                // `weak T` (gol): the word, then a type on the same line
                if is_weak_prefix(cursor, i) {
                    i += 1;
                    continue;
                }

                if is_function_type(cursor, i) {
                    return skip_function_type(cursor, i);
                }

                return skip_named_type(cursor, i);
            }
            // a prefix needs its type on the same line: a `?` that ends the line is the try operator
            TokenKind::Symbol(Symbol::Question) => {
                i += 1;
                if cursor.nth(i).nl_before {
                    return None;
                }
            }
            // `dyn A + B`, `impl A + B`: one or more bounds
            TokenKind::Keyword(Keyword::Dyn | Keyword::Impl) => {
                let mut end = skip_type(cursor, i + 1)?;
                while is_symbol(cursor, end, Symbol::Add) {
                    end = skip_type(cursor, end + 1)?;
                }
                return Some(end);
            }
            // `&&T` and `**T` lex as one token each: two prefixes
            TokenKind::Symbol(Symbol::And | Symbol::LogicalAnd) => {
                i += 1;
                if matches!(
                    cursor.nth(i).kind,
                    TokenKind::Keyword(Keyword::Mut) | TokenKind::Lifetime(_)
                ) {
                    i += 1;
                }
            }
            TokenKind::Symbol(Symbol::Mul | Symbol::Pow) => i += 1,
            // `async Fn(A) R`
            TokenKind::Keyword(Keyword::Async) => i += 1,
            TokenKind::Symbol(Symbol::RoundOpen) => {
                return Some(cursor.matching_close_from(i)? + 1);
            }
            // `[3]int`, `[]int`, `[&]int`, `[dyn]int`: skip the brackets, then the element type
            TokenKind::Symbol(Symbol::SquareOpen) => i = cursor.matching_close_from(i)? + 1,
            _ => return None,
        }
    }
}

/// `weak` at `i` with a type on the same line (GOL.md 3). Anything else is a type called `weak`.
fn is_weak_prefix(cursor: &mut FaultCursor, i: usize) -> bool {
    let is_weak = matches!(&cursor.nth(i).kind, TokenKind::Ident(word) if word.as_str() == "weak");
    if !is_weak || cursor.nth(i + 1).nl_before {
        return false;
    }

    let next = &cursor.nth(i + 1).kind;
    starts_type(next) && !matches!(next, TokenKind::Symbol(Symbol::Lesser))
}

/// `Fn(`, `FnMut(` or `FnOnce(` at `i`, with the `(` touching the name.
fn is_function_type(cursor: &mut FaultCursor, i: usize) -> bool {
    let is_fn = matches!(
        &cursor.nth(i).kind,
        TokenKind::Ident(word) if matches!(word.as_str(), "Fn" | "FnMut" | "FnOnce")
    );
    if !is_fn {
        return false;
    }

    is_symbol(cursor, i + 1, Symbol::RoundOpen) && cursor.touches_nth(i, i + 1)
}

/// `Fn(A, B) [R]` at `i`: the result type is there when a type starts on the same line.
fn skip_function_type(cursor: &mut FaultCursor, i: usize) -> Option<usize> {
    let end = cursor.matching_close_from(i + 1)? + 1;
    let next = cursor.nth(end);
    if next.nl_before || !starts_type(&next.kind) {
        return Some(end);
    }

    skip_type(cursor, end)
}

/// A name with its path (`Ast.File`), type arguments and view marker, at `i`.
fn skip_named_type(cursor: &mut FaultCursor, mut i: usize) -> Option<usize> {
    i += 1;
    // a `.` that touches the next name belongs to the path
    while is_symbol(cursor, i, Symbol::Dot) {
        let named = matches!(cursor.nth(i + 1).kind, TokenKind::Ident(_));
        if !named || !cursor.touches_nth(i, i + 1) {
            break;
        }

        i += 2;
    }

    // type position: spacing inside the arguments is free
    if is_symbol(cursor, i, Symbol::Lesser) {
        let close = scan_angle(cursor, i, true)?;
        // `Map<K, V>.Entry`
        let member = is_symbol(cursor, close + 1, Symbol::Dot)
            && matches!(cursor.nth(close + 2).kind, TokenKind::Ident(_))
            && cursor.touches_nth(close + 1, close + 2);
        let end = if member { close + 3 } else { close + 1 };
        return Some(skip_view(cursor, end));
    }

    Some(skip_view(cursor, i))
}

/// After a named type: the view marker (`&`, `&'a`, `&['a, 'b]`) when there is one, as the index after it.
fn skip_view(cursor: &mut FaultCursor, i: usize) -> usize {
    if !is_symbol(cursor, i, Symbol::And) || !touches_previous(cursor, i) {
        return i;
    }

    if matches!(cursor.nth(i + 1).kind, TokenKind::Lifetime(_)) {
        return i + 2;
    }

    let lifetimes = is_symbol(cursor, i + 1, Symbol::SquareOpen)
        && matches!(cursor.nth(i + 2).kind, TokenKind::Lifetime(_));
    if lifetimes && let Some(close) = cursor.matching_close_from(i + 1) {
        return close + 1;
    }

    i + 1
}

/// For the `<` at lookahead index `open`, the index of the token that closes it (`>`, or `>>` counted as two
/// closers). Only type-like tokens may sit between; with `bounds` also `:` and `+` (generic definitions,
/// `<T: Display + Clone>`).
fn scan_angle(cursor: &mut FaultCursor, open: usize, bounds: bool) -> Option<usize> {
    let mut depth = 0usize;
    // the tokens before this one are inside the brackets of an array length, which is an expression
    let mut after_length = open;
    // ends at the first token that is not type-like, at the latest at `EndFile`
    for i in open.. {
        if i < after_length {
            continue;
        }
        if i > open
            && is_symbol(cursor, i, Symbol::SquareOpen)
            && let Some(after) = after_array_prefix(cursor, i)
        {
            after_length = after;
            continue;
        }
        // the dot of a path, `a.B` or `field.ty`: it touches a name on both sides
        if is_symbol(cursor, i, Symbol::Dot) && is_path_dot(cursor, i) {
            continue;
        }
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
            | TokenKind::Lifetime(_)
            | TokenKind::InternalType(_)
            | TokenKind::Literal(tokenizer::token::Literal::Uint(_))
            | TokenKind::Keyword(Keyword::Mut | Keyword::Dyn | Keyword::Impl)
            | TokenKind::Symbol(
                Symbol::Comma
                | Symbol::Question
                | Symbol::And
                | Symbol::Mul
                | Symbol::RoundOpen
                | Symbol::RoundClose
                | Symbol::SquareOpen
                | Symbol::SquareClose,
            ) => {}
            // `<const N uint>`
            TokenKind::Keyword(Keyword::Const) if bounds => {}
            // `Item = T` binds an associated type
            TokenKind::Symbol(Symbol::Colon | Symbol::Add | Symbol::Assign) if bounds => {}
            _ => return None,
        }
    }

    None
}

fn is_path_dot(cursor: &mut FaultCursor, i: usize) -> bool {
    matches!(cursor.nth(i + 1).kind, TokenKind::Ident(_))
        && touches_previous(cursor, i)
        && cursor.touches_nth(i, i + 1)
}

/// The token after the `[..]` at `i`, when it is the prefix of an array type: it stands where a type may
/// and a type follows it.
fn after_array_prefix(cursor: &mut FaultCursor, i: usize) -> Option<usize> {
    let before = matches!(
        cursor.nth(i - 1).kind,
        TokenKind::Lifetime(_)
            | TokenKind::Keyword(Keyword::Mut)
            | TokenKind::Symbol(
                Symbol::Lesser
                    | Symbol::Comma
                    | Symbol::And
                    | Symbol::LogicalAnd
                    | Symbol::Mul
                    | Symbol::Pow
                    | Symbol::Question
                    | Symbol::SquareClose
            )
    );
    if !before {
        return None;
    }
    let after = cursor.matching_close_from(i)? + 1;
    let next = cursor.nth(after).kind.clone();
    starts_type(&next).then_some(after)
}

fn is_symbol(cursor: &mut FaultCursor, i: usize, symbol: Symbol) -> bool {
    matches!(&cursor.nth(i).kind, TokenKind::Symbol(s) if *s == symbol)
}

/// Token `i` starts exactly where token `i - 1` ends.
fn touches_previous(cursor: &mut FaultCursor, i: usize) -> bool {
    if i == 0 {
        return cursor.touches_prev();
    }

    cursor.touches_nth(i - 1, i)
}
