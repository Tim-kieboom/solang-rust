# testSolang: calc

A small calculator language written in sol, to check that the grammar holds up in real code. It is
**not compiled yet**: the parser in `crates/` only covers slice 1, so most of this is written ahead of it.

```
let r = 2
let area = pi() * r ^ 2
area
max(area, sqrt(2))
```

## Layout

| file | package | what it shows |
|---|---|---|
| `src/main.sol` | root | `pub main() Res<none, str>`, a limited type validated at the edge (`Precision`, `tryFrom` in, base cast out), `->Err{..}` then `?`, f-string format specs, `std.env` |
| `src/lexer/token.sol` | `lexer` | `enum .. as &str` (implied `'static`), view types `Token&` / `Spanned&`, struct-like payloads, `AutoClone` in a trailing method block, compact `impl Display` |
| `src/lexer/lexer.sol` | `lexer` | `struct Lexer&` with `'This`, `impl Iterator` inside a method block, `is` in `for` conditions, or-patterns of chars, `.None{ unreachable() }`, `->Err{..}`, arm bindings hiding an outer name (O136), `pub(crate)` |
| `src/lexer/lookahead.sol` | `lexer` | **two named lifetimes** (O140): `struct Lookahead&['a, 'src]` holds a `&'a mut Lexer&'src` (the `MutBorrowsView` case), returns `'src` tokens; used elided as `Lookahead&` |
| `src/lexer/test_lexer.sol` | `lexer` | generators with a declared type, `.Err{panic}`, `is` with literal fields, a lookahead test |
| `src/parser/ast.sol` | `parser` | recursive views behind `*Expr&`, an `as &str` enum reused through its text (`BinOp.tryFrom(<&str>.(s))`), `Display` through a `render` method |
| `src/parser/parser.sol` | `parser` | a Pratt parser in a view type that owns its tokens (no `MutBorrowsView`), `#[from]` and `?`, `.None{ break }`, `is not`, `!=` instead of a pattern that would bind |
| `src/parser/test_parser.sol` | `parser` | test helpers with their own names (the package namespace is shared, O132) |
| `src/eval/eval.sol` | `eval` | package-private fields, `Map`, a nested function whose parameters hide the outer ones, string patterns, `.copy` |
| `src/report/report.sol` | `report` | **two named lifetimes** (O140): `struct Report&['src, 'f]` with a separate head `Report&['src, 'f]::{ .. }`, a method returning `&'src str`, `->Some{..}` then a new `.None{..}` chain |
| `src/report/test_report.sol` | `report` | a line that outlives the fault it came from: the reason for the second lifetime |
| `src/eval/test_eval.sol` | `eval` | `.Ok{ panic(..) }` to unwrap the fault side, `is` bindings in an `&&` chain |
| `tests/test_calc.sol` | black box | only `pub` items: `parse`, `Env.make`, `Env.run` |

Visibility follows O132: helpers have no modifier (the package), the lexer API used by `parser` is `pub(crate)`,
and what `main` and `tests/` use is `pub`. Types that appear in a `pub` signature are `pub` too (`ParseFault` holds a `LexFault` and a `Token&`).

## What writing it turned up

Fixed in GRAMMAR.md:
- The view-type example in 3.1 wrote `impl Iterator<Token&'This>`, but `Iterator` has an associated `type Item`.

The rules caught real mistakes while writing:
- `mut env := Env.make()` in `main.sol` would hide the import `std.env` (`ShadowedName`): renamed to `calc`.
- A local `precision` next to a function `precision()` is the same fault: the function is `readPrecision`.

Decided because of the sample:
- Where a variant chain ends (O137): one run of `.V{..}` blocks is one chain, so `x.None{..}.Err{panic}` is `UnknownChainVariant`;
  `test_lexer.sol` uses two statements.
- Types carry the view marker, names do not (O138): `[dyn]Spanned&.()` and `[dyn]Token&.[..]` are cast targets, so they keep the `&`;
  `Lexer.make(src)` and `Token.Ident(..)` use the name.
- Lifetimes after `&`, never in `<..>` (O140): `Lookahead&['a, 'src]` and `Report&['src, 'f]` are the two types that need more than one.
  Each has a test that only borrow checks with two lifetimes (`firstName`, `lineOfFirstFault`). `Lexer.word` had `Token&['This, 'a]`,
  which is `LifetimeCount` (`Token&` has one lifetime) and `SingleUseLifetime` (`'a`): now `Token&'This`.
- Reborrow coercion for built-in pointers (O139): `this.eval(left)` instead of `this.eval(&**left)`, `name` instead of `*name`,
  `run(&program)` instead of `run(&program[..])`. No user `Deref` is involved.

Friction that is a trade-off, not a bug:
- A limited type fits validated input (`Precision`) but not a constant table: the binding powers in `BinOp.power` are plain `u8`, because every limited value must come from `tryFrom`.
- `'This` versus the elided `&this` lifetime matters exactly where expected: `Lexer.word` and `Lexer.text` return `'This` data; without it the token would borrow the lexer.

## Prelude names assumed but not in PRELUDE.md

`char.lenUtf8()`, `Map<K, V>` with `Map.()`, `get(key &K)` (not generic, so the coercion applies) and `insert`, `std.env.args()`, `f64.PI`, `Formatter.pad` (named in GRAMMAR 5.1),
`str.find(char) ?uint` / `str.rfind(char) ?uint`, `str.repeat(n uint) str`, `str.endsWith(&str) bool`, `Option.take()`.
(PRELUDE.md wrote `iter() Iterator<&T>` and `chars() Iterator<char>`; now `impl Iterator<Item = ..>`.)

The old contents of `testSolang` (the syntax tour, `test_syntax/*`, generated `output/`) are archived in
`~/molLang-testMol-backup-2026-12-21.tar.gz`.
