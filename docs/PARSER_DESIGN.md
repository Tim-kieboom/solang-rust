# Parser architecture (v2 design)

Companion to `GRAMMAR.md`. This document fixes the **top-level structure** only: the layers, who owns
what, and the rules that keep every function small. It contains signatures and sketches, not the parser.

Priorities, in order: **(1) simple and clean, (2) correct and recoverable, (3) fast enough** (linear time,
no per-token allocation, no backtracking). Nothing here trades clarity for speed.

---

## 1. Why the current parser is messy (what the design must remove)

| Symptom | Root cause | v2 answer |
|---|---|---|
| `skip_end_lines` calls scattered everywhere, multi-line args fail | newline is a **token** every function must remember to skip | newline becomes a **flag on the next token** (section 3) |
| `TryResult` with `NotValue` vs `Error`, masked errors, hangs | the parser **guesses, fails, rewinds** | decide **before** consuming, by a pure lookahead classifier (section 5); no snapshots |
| `Result` return **and** `krate.faults` push | two error channels | one `Diagnostics` sink, one tiny `Abort` marker (section 6) |
| 22 `todo!()` | unsupported syntax has no home | `unsupported()` fault, every grammar `[later]` has a stub (section 8) |
| 6-argument `parse()`, hidden `root` write | parser reaches into `GlobalContext` | narrow `Arenas` + `Diagnostics` inputs (section 7) |
| operator knowledge in 4 places | parser keeps its own `Operator` enum | parser reads the AST operator table |
| lookahead done by snapshot and rewind of the lexer | no read-only lookahead | lazy lexer behind a **consume-only buffer** with on-demand lookahead (section 3) |

---

## 2. Pipeline

```
source bytes
   │  Lexer (existing; pulled one token at a time, never rewound)
   ▼
TokenBuffer  (lazy, consume-only, lookahead on demand)   // section 3
   │  parser (recursive descent + Pratt, no backtracking)
   ▼
ast::File  +  Diagnostics                                // faults and warnings, one list
```

The file is **never** lexed up front. Tokens are produced when the parser looks at them and dropped once consumed,
so memory is proportional to the longest lookahead (one statement's parenthesis group at worst), not to the file.
The lexer is a plain forward iterator; there is no `save_snapshot`/`load_snapshot` any more.

### 2.1 Required lexer changes (small, do first)

1. Never produce negative literals (GRAMMAR 1.1). `-` is always a `Symbol`.
2. `1..3` and `1..=3`: a `.` after digits is part of the number only if a digit follows it.
3. Keep `>>` as a shift token (the parser splits it, GRAMMAR 5.2).
4. **Newlines are not tokens.** The lexer already skips whitespace; when it skips one or more newlines it sets
   `nl_before: true` on the *next* token it returns. `TokenKind::EndLine` is deleted. (Section 3.1.)
5. Lexer errors do not abort lexing: report the fault into `Diagnostics` and return an `Invalid(char)` token so the
   stream continues.
6. The keyword set is GRAMMAR section 1: `new`, `undefined` and `union` are **not** keywords (O111, O120, O121; `new` is a prelude
   function), `limit`, `task`, `spawn`, `async`, `await` are. There is no `</` token (O123): `a </ b` lexes as `<` `/`.

---

## 3. The token buffer: lazy, forward-only

```rust
pub struct Token { pub kind: TokenKind, pub span: Span, pub nl_before: bool }   // nl_before: a newline sits between the previous token and this one

pub struct TokenBuffer<'src> {
    lexer:   Lexer<'src>,
    names:   &'src mut Interner,        // the lexer interns idents/strings as it goes
    diag:    &'src mut Diagnostics,     // lexer faults land here
    buf:     VecDeque<Token>,           // buf[0] is the current token; always filled
    prev_end: u32,                      // end offset of the last consumed token (for `touches`)
}
```

Invariant: **`buf[0]` always exists** (the buffer eagerly lexes one token ahead on every `bump`), so reading the
current token is a plain `&self` access with no lexing branch. Only lookahead beyond the current token
(`nth(n)`, `skip_balanced`) may lex more, and those take `&mut self`.

Why this is enough:

| Need | How the lazy buffer provides it |
|---|---|
| 1-2 token peeks | `nth(1)`, `nth(2)`: lexes at most 2 tokens, stays in the deque |
| skip to the matching `)` (GRAMMAR 6 rule 5) | `matching_close()`: walks the buffer counting depth, lexing more only if needed; the walked tokens stay buffered, so each token is lexed **once** and then consumed normally |
| tight generics scan (5.2) | `nth(k)` loop, stops at the first non-type token, in practice a handful |
| tight open/close | `Token.span.start == prev_end` / the stored previous token's end |
| recovery skip | forward-only, counts depth as it goes, no table needed |

### 3.1 How the newline rules fall out (GRAMMAR 1.2)

| rule | in the parser |
|---|---|
| newline = statement terminator | `at_stmt_end()` = `;` or `}` or EOF or `cur.nl_before` |
| newline ignored after a binary operator | the operand is parsed without looking at `nl_before` |
| a line starting with an operator starts a new statement | the Pratt loop only continues if `!cur.nl_before` |
| `object\n.method()` continues | the postfix loop accepts `.` / `->` regardless of `nl_before` |
| newline after `,`, trailing-comma rule before a closer | one place: the `list` helper (4.3) |
| `else` on the next line | `if` parsing accepts `else` regardless of `nl_before` |
| item lists `import ( .. )`, `extern "C" ( .. )` (rule 6) | the `item_list` helper (4.3): a newline separates items, no trailing comma needed before `)` |

### 3.2 Cost model (why this is not slower than a slice)

- every token is lexed exactly once and never copied again; `bump` moves a `Token` out of a deque;
- the deque stays tiny (usually 1-3 entries), so it lives in cache;
- `Token` can be shrunk later **independently** (an ident or string payload as an interned id instead of an `Arc`
  clone) with no parser change, because the parser only sees `Cursor`;
- the lexer is no longer asked for `Result<Token>` per call: errors are side-channel faults.

If a profile ever shows the deque indexing, the buffer can become a fixed ring with the same API.

---

## 4. Layers inside the parser crate

```
parser/src/
  lib.rs            pub fn parse_file(..)           // the only public API
  cursor.rs         Cursor over TokenBuffer: current, nth, bump, eat, expect, touches_prev, matching_close
  diag.rs           Diagnostics, Abort, PResult
  list.rs           delimited-list helper (the comma/closer/newline rules, once)
  classify.rs       pure lookahead: what starts here? (GRAMMAR section 6 and 5.2)
  recover.rs        synchronisation
  limits.rs         recursion guard, loop progress guard
  ty.rs             types
  pattern.rs        patterns (declare, foreach, tuple / named tuple / struct destructure)
  expr/             mod (Pratt) · primary · postfix · call · literal · control (if/for/match) · range
  stmt/             mod · declare · assign
  item/             mod · import · function · method · cast · global · type_ (alias, distinct, limit) · struct_ · enum_ · trait_ · extern_
  tests/            mirrors the module tree
```

Rule of thumb: **one grammar production = one function**, named after the production, living in the file for its
section of GRAMMAR.md. A reader should be able to open `GRAMMAR.md` section N and find the code in one file.

### 4.1 `Cursor` (pure token access, knows nothing about the AST)

```rust
pub struct Cursor<'src> { buf: TokenBuffer<'src> }

impl<'src> Cursor<'src> {
    // current token: &self, never lexes (invariant: buf[0] exists)
    pub fn kind(&self) -> &TokenKind;
    pub fn span(&self) -> Span;
    pub fn nl_before(&self) -> bool;
    pub fn touches_prev(&self) -> bool;               // tight-generics check

    // consuming
    pub fn bump(&mut self) -> Token;                   // never moves past EndFile; refills buf[0]
    pub fn eat(&mut self, k: &TokenKind) -> bool;

    // lookahead: read-only for the parser's purposes, may lex more into the buffer
    pub fn nth(&mut self, n: usize) -> &Token;         // clamps to EndFile
    pub fn matching_close(&mut self) -> Option<usize>; // index (in buffer terms) of the closer for the current opener
}
```

There is **no snapshot and no restore**. Lookahead only appends to the buffer; "undo" does not exist. The only
state that changes the parse is consuming, and a function that consumed nothing provably did not change the parser.

### 4.2 `Parser` (owns the cursor and the sinks)

```rust
pub struct Parser<'a> {
    cur:    Cursor<'a>,
    ast:    &'a mut Arenas,        // expressions, statements, functions, bodies (section 7)
    diag:   &'a mut Diagnostics,
    names:  &'a mut Interner,
    ctx:    Restrictions,          // bitflags, see below
    depth:  u32,                   // recursion guard
}
```

`Restrictions` carries context that changes what is legal, passed down by value or saved/restored with
`with(R::NO_VARIANT_BLOCK, |p| ...)`:

- `NO_VARIANT_BLOCK`: inside `if`/`for`/`match` heads `.IDENT {` / `->IDENT {` is not a variant access block, the `{` is the
  head's block (GRAMMAR 5.4). Struct literals need no restriction: they are written with parentheses (O117), so a `{` in
  expression position is always a block.
- `IN_FUNCTION`: statements may be nested functions; visibility on them is a fault (O8).
- `IN_METHOD`: `this` / `This` are legal.

### 4.3 The `list` helper: the comma rules, written once

Everything comma-separated (args, including struct literals and named tuples; params; arrays; tuples; enum variants and payloads;
import groups; generics; match arms) goes through one function:

```rust
fn list<T>(
    &mut self,
    open: Sym, close: Sym,
    mut item: impl FnMut(&mut Self) -> PResult<T>,
) -> PResult<Vec<T>>
```

It implements GRAMMAR 1.2 exactly: items separated by `,`; a trailing `,` is optional; **a newline before the
closer requires the previous token to be `,`**; it recovers per item (a bad item skips to the next `,` or the
closer at the same depth, counting brackets as it goes) so one error does not lose the whole list.

If this helper is right, every list in the language is right, and the "newline before `)`" bug class cannot return.

The one exception has its own small helper, `item_list`: the parenthesised **item lists** of `import ( .. )` and `extern "C" ( .. )`
(GRAMMAR 1.2 rule 6, O103), where a newline separates items like statements, `,` may separate items on one line, and no trailing comma
is needed before `)`. Inside one item (a group `{..}`, a parameter list) the ordinary `list` rules apply again.

---

## 5. No backtracking: the classifier

The hard part of the grammar is deciding what a statement or `<` *is*. Instead of parsing speculatively,
a **pure function over tokens** decides first; the parser then commits.

```rust
// classify.rs  (GRAMMAR section 6)
pub enum StmtStart { Declare, TupleDeclare, StructDeclare, Assign, Function, Method, MethodBlock, Cast, ExprStmt, Item(ItemKw), Keyword(..) }

pub fn stmt_start(c: &mut Cursor) -> StmtStart;      // rules 1-8, `matching_close()` for the `(...)` scan; `Upper(..) :=` is StructDeclare (rule 5)
pub fn generic_args_follow(c: &mut Cursor) -> bool;  // 5.2: tight open, balanced scan, tight close
```

Properties:

- takes `&mut Cursor` only because lookahead may lex into the buffer; it returns an enum, **consumes nothing** (the position never moves), allocates nothing;
- the paren scan is O(length of the group) and each scanned token is lexed once and reused by the real parse; the `<`..`>` scan only runs after a *tight* `<` and stops at the first non-type token;
- it is the one file that contains the ambiguous grammar, and it is unit-testable without any parser: feed
  tokens, assert the enum. Every `ok`/`err` example in GRAMMAR section 6 becomes a one-line test.

Because the decision is made before consuming, a construct either starts (and then errors are real errors) or
does not (and a different production runs). `NotValue` stops existing.

---

## 6. Errors: one channel

```rust
pub struct Abort;                       // zero-sized marker: "a fault was already recorded"
pub type PResult<T> = Result<T, Abort>;

pub struct Diagnostics { items: Vec<ast::Fault> }   // errors AND warnings (Faultable already has FaultMode::Warning)
impl Diagnostics { pub fn error(&mut self, kind, span) -> Abort; pub fn warn(&mut self, kind, span); }
```

Rules:

1. A fault is recorded **exactly once, at the place it is detected**, and that call returns `Abort`.
   Callers use `?` and never record again, never inspect the fault, never convert it.
2. `Abort` is caught only at **recovery points**: the statement list, the item list, and the `list` helper.
   Nowhere else.
3. Warnings go through `warn` and do not abort. (`mut add()` is a fault now, O118, not the old redundancy warning.)
4. `parse_file` returns `(ast::File, Diagnostics)`; the caller decides what to do with them. No writes to a global
   crate list from inside the parser.

### Recovery (recover.rs)

At a recovery point after `Abort`:

- statement list: skip tokens, counting bracket depth, until the *next* token is at **depth 0** and has `nl_before`, or is `;`, or is the
  enclosing `}` (do not consume it). The check is on the next token, so the first token of the following
  statement is never swallowed (this was the `fault_in_one_*_does_not_stop_the_next` bug).
- item list: same, plus stop at a token that is an item keyword at line start.
- `list`: stop at `,` or the closer at the same depth.
- **progress guard:** if recovery did not advance the cursor, force one `bump()`. A loop that cannot be
  stopped by a fault is impossible by construction.

Optional later: an `ExpressionKind::Error` node so an expression with a bad sub-expression still yields a tree
(useful for an IDE). The `Abort` design does not prevent it.

---

## 7. Inputs and output: a narrow API

```rust
pub struct ParseInput<'a> { pub source: &'a [u8], pub file: FileId }

pub struct Arenas {                 // the only part of the AST the parser mutates
    pub expressions: IdArena<ExpressionId, Expression>,
    pub statements:  IdArena<StatementId, Statement>,
    pub functions:   IdArena<FunctionId, Function>,
    pub bodies:      IdArena<BodyId, Body>,
}

pub fn parse_file(input: ParseInput, arenas: &mut Arenas, names: &mut Interner)
    -> (ast::File, Diagnostics);
```

- The parser no longer sees `GlobalContext`, `CrateId` or `root`. The driver that reads files and builds packages
  owns those, and passes `&mut Arenas` (today's `Crate` fields) in.
- This is also the **parallelism seam**: if later each file gets its own `Arenas` and ids are offset when merged,
  only the driver changes. Decide per-file arenas now or later, the parser is unaffected.
- Types are inline `TypeNode` values: delete the unused `Crate.types` arena and `TypeNodeId`, or commit to ids; do
  not keep both. Remove `Body.id` (redundant).

---

## 8. Unsupported and `[later]` syntax

Every grammar rule marked `[later]` already has its entry point:

```rust
fn unsupported(&mut self, what: &'static str) -> Abort   // records "not supported yet: struct" and aborts
```

The keyword dispatch (`struct enum trait impl match ...`) calls it. Result: zero `todo!()`, and the day
`struct` lands, it replaces one call. Parsing never panics on any input; this is tested (section 10).

---

## 9. Operators: one table

`ast` owns one table: token → `{ kind, precedence, associativity }` for binary and unary operators.

```rust
// ast
impl BinaryOperatorKind { pub fn from_token(&TokenKind) -> Option<(Self, Precedence, Assoc)>; }
```

The Pratt loop is then about 25 lines and contains no operator names:

```rust
fn expr_bp(&mut self, min: Precedence) -> PResult<ExpressionId> {
    let mut lhs = self.unary()?;
    loop {
        if self.cur.nl_before() { break }                    // a new line ends the expression
        let Some((op, prec, assoc)) = BinaryOperatorKind::from_token(self.cur.kind()) else { break };
        if prec < min { break }
        self.cur.bump();
        let rhs = self.expr_bp(prec.next(assoc))?;           // operand may start on the next line
        lhs = self.alloc_binary(op, lhs, rhs);
    }
    Ok(lhs)
}
```

Ranges (precedence 0, optional operands) and keyword-like operators are handled by `expr/range.rs`, not by giving
keywords precedence numbers. Remove the precedence values from `Keyword`.

---

## 9b. Guards that make hangs and stack overflows impossible

- **Recursion depth:** `enter()`/`leave()` counter around `expr`, `ty`, `block`; beyond ~256 levels, a fault
  "nested too deeply" instead of a stack overflow.
- **Loop progress:** every `loop`/`while` in the parser goes through `progress!(self, { body })`, which records
  `pos` before the body and, in debug builds, asserts it advanced (release: force a `bump`). The
  `a < b` and `a.b` hangs would have been caught by the first test run.
- **No `unwrap`/`todo!`/`unreachable!`** in the parser crate (`#![deny(clippy::unwrap_used, clippy::todo)]`).

---

## 10. Testing strategy

1. **Classifier tests** (`classify.rs`): tokens in, enum out. All of GRAMMAR section 6 and 5.2.
2. **Grammar examples**: each `ok`/`err` block in GRAMMAR.md becomes a table row
   `ok!("add(a int) int => a")` / `err!("f <int>(1)", FaultKind::..)`. Compare real AST enums (the existing
   `Shape` harness), never rendered text.
3. **Termination and no-panic**: for every `ok` example, parse **every prefix** and **every single-token
   deletion**; assert it returns (with a timeout) and never panics. This is cheap and finds the hang/`todo!` class.
4. **Recovery**: for each statement kind, `bad\nnext` must report exactly one fault and still parse `next`.
5. **Token buffer**: `nl_before`, `nth` lookahead, `matching_close`, and that lookahead never changes the consumed sequence (lex the same source via `nth`-heavy and `bump`-only paths, compare).

---

## 11. Alternatives considered

- **Parser generator / combinators (chumsky, winnow, LALR):** rejected. The grammar's context rules (tight
  generics, newline rules, the variant-block restriction in conditions) are easier to express and debug in plain recursive
  descent, and error messages are fully in our hands.
- **Lossless CST (rowan style):** rejected for now. It is the right base for a formatter or IDE, but doubles the
  tree layers. Every consumed token passes through `Cursor::bump`, which is the one hook a CST builder would need, so it can be
  added later without changing the parser's control flow.
- **Lex the whole file into a `Vec<Token>` first:** rejected on memory (about 50-60 bytes per token held for the whole
  file, re-lexed on every IDE keystroke) even though it makes lookahead trivial. The lazy buffer gives the same
  read-only lookahead and the same O(n) total work with memory bounded by the lookahead.
- **Keep the old lazy stream with snapshots:** rejected. Rewinding is where the backtracking came from.
  Lookahead is now append-only.
- **`Error` nodes everywhere from day one:** deferred (section 6). `Abort` plus statement-level recovery is
  simpler and covers the goal; error nodes can be added at expression level afterwards.

---

## 12. Suggested build order

Each step ends green (tests pass) before the next begins.

1. Lexer fixes (2.1, including `nl_before` and no `EndLine`) + `TokenBuffer` + tests.
2. `Cursor`, `Diagnostics`/`Abort`, `limits`, `recover`.
3. `list` helper + `classify.rs` with its tests. (These two hold all the hard rules.)
4. `ty`, `pattern`, then `expr/` (Pratt, primary, postfix, call, control flow, ranges).
5. `stmt/` (declare, assign, return, nested function), then `item/` (import, function, method, global).
6. Stubs for `[later]` syntax; the termination/prefix test over every example.
7. Delete the old parser, wire the driver, then `[later]` features one by one in grammar order
   (struct, enum, trait, match, casts, ...).
