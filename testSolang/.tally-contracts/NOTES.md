# testSolang: .tally-contracts

**Frozen on 2026-12-30 (O177).** Contracts (GRAMMAR 10) and strictness levels (GRAMMAR 12) are put off until the
compiler in sol runs. This is the version of `tally` that uses them, kept as it was so that the proposals can be
picked up again with the code that tried them. It is hidden (the leading `.`), is not compiled, and is not updated
when the grammar changes. The live sample is `tally`, in plain sol with capabilities (section 11).

A small double-entry ledger library, written to try three proposals in GRAMMAR.md: **contracts** (section 10:
`requires`, `ensures`, `invariant`, `law`, `#[property]`), **capabilities** (section 11: a `Dir` handed in, `holds fs`)
and **strictness levels** (section 12: per-package levels, `+% +| +?`, `Finite`). None of them is decided, so this
crate tests the proposals as much as sol. It is **not compiled**.

## Layout and levels

`Sol.toml` has no `[strict]`, so the crate is at the default (S20); a package above it states its level on the first line of each of its files, `#![strict(critical)]` (12.2, S13). Test files are checked at the default (S14).

| file | package | level | what it shows |
|---|---|---|---|
| `src/lib.sol` | root | default | `pub import` re-exports, a doc test, the table of levels |
| `src/money/money.sol` | `money` | `critical` | `+?` in code and in contracts, slice patterns instead of `w[0]`, a limited type that makes `/` safe, an `unreachable` with a message where the proving rules cannot see a guard, contracts on every `pub` function |
| `src/money/test_money.sol` | `money` | default | example and property tests (test files: the default) |
| `src/hash/hash.sol` | `hash` | `critical` | FNV-1a with `*%`, where wrapping *is* the algorithm; `fingerprint` covered by a property test instead of a contract |
| `src/hash/test_hash.sol` | `hash` | default | the published test vector, and `#[property(covers: ..)]` (12.7) |
| `src/ledger/ledger.sol` | `ledger` | `careful` | stacked invariants, `invariant.test`, `unreachable` with messages, `+?` in `Totals.add`; `const` only where contracts need it |
| `src/ledger/test_ledger.sol` | `ledger` | default | a hand-written `Arbitrary` where the derived one would reject almost everything |
| `src/period/period.sol` | `period` | default | invariants, `impl const Ord`, a binary search whose `ensures` is the linear scan |
| `src/period/test_period.sol` | `period` | default | property tests on a type generated through its `pub` API |
| `src/combine/combine.sol` | `combine` | default | a trait with four `law`s over a partial operation |
| `src/export/export.sol` | `export` | default | `CsvExport(dir Dir) holds fs`; `a[i]` and an unchecked `- 1`, which `careful` would reject |
| `src/export/test_export.sol` | `export` | default | tests that take a temporary `Dir` from the harness (11.5) |
| `tests/test_tally.sol` | black box | default | the public API |

## Strictness: what writing it turned up

Each problem below is folded into GRAMMAR.md section 12 as a draft decision; the crate follows them.

| # | problem | resolution |
|--:|---|---|
| 1 | a package was `critical` only because each file said `#![strict(critical)]`; a new file without it silently dropped to the floor | **S13**: every file still states the level (it stays visible where the code is), and a file that states less than its package is `MissingStrictness` with a safe fix. A per-package list in `Sol.toml` was tried and dropped: the level disappeared from the file and the list grew with every package |
| 2 | `contracts` turned one-liners into blocks with restated contracts (`Money.of`, `isZero`), and a hash has no honest contract | **S15**: a `#[property(covers: ..)]` test or a trait `law` covers a function; `const` expression bodies are exempt. `fingerprint` is covered, the `#[allow]` is gone |
| 3 | `/` and `%` by zero were hidden panics no restriction listed | **S16**: `noHiddenPanic` needs a divisor proved non-zero (a limited type does it, as `Parts` in `split`) or `/?` `%?` |
| 4 | the proving rules cannot use an `if` guard: `(each +? 1).None{ unreachable(..) }` in `split` | open in 12.4: a fifth rule for `x + 1` inside `if x < y { }` |
| 5 | `CouldBeConst` as an error made nearly every function `const` | **S17**: `CouldBeConst` stays a warning; `ledger` keeps `const` only where contracts and invariants need it |
| 6 | one `careful` package forces `overflow = "panic"` on the crate's profiles | **S18**: restrictions that check `Sol.toml` apply crate-wide; stated in 12.1 |
| 7 | a plain `+` in an `ensures` is rejected too, and `+?` read better there | **S19**: stated in 12.4 |
| 8 | test files need `.Err{panic}` and `a[i]` | **S14**: test and bench files are checked at the default |
| 9 | `critical` cost nothing where wrapping is the algorithm (`hash` with `*%`) | no change |

## Contracts: what writing it turned up

Each problem below is folded into GRAMMAR.md section 10 as a draft decision; the crate follows them.

| # | problem | resolution |
|--:|---|---|
| 1 | `invariant` clauses sit between `)` and a trailing `::{ .. }`, and `::` could not start a line | **C14**: after `invariant` clauses the `::` may start the next line (`Period` uses it) |
| 2 | a struct literal from another package skipped the invariant: `Period(start: 9, end: 1)` (pub fields) | **C11**: `InvariantLiteral`, a literal of a type with an invariant only in its own package |
| 3 | were contracts checked while another contract runs? Eiffel says no, and then the bad `Period` was never caught | **C12**: yes, except a function's own contracts inside its own contract (ends recursion) |
| 4 | `const` spread to eleven methods (one `&mut`); closures in contracts had no rule | **C13**: `const` closures checked at the `const Fn` bound, a `const` prelude for iterators and collections, the lint `CouldBeConst` |
| 5 | with checked sums `combine` is partial, and associativity holds only where both groupings fit | **C16**: laws guard with `implies`; written into 10.5 as the example |
| 6 | an associated constant cannot hold a `Map` (`NotStaticData`) | no change: `Combine` has `unit()` |
| 7 | "balances equal a replay of the entries" made n posts O(n²) in debug builds | **C14**: `invariant.test`, run only under `sol test`; `Ledger` now has it |
| 8 | `u32 limit 1..` asked for four billion parts; `Entry.make` rejected almost every random input; trait impls and the invariant check | **C15**: generator sizes (`maxSize`), a failing constructor counts as a reject, `TooManyRejects` names the type; **C11**: trait impl methods count as `pub` |
| 9 | `implies` had to short-circuit or `a + b` in an `ensures` would overflow | **C16**: stated in 10.2 |

Smaller things:
- A test helper named `parts` would be hidden by `split`'s parameter `parts` (`ShadowedName`, O136); it is `partsOf`.
- `assertEq` is generic, so a `[&]Period` is not coerced (O139); the tests copy out with `[dyn]Period.(set.periods())`.

## Assumed APIs

`Arbitrary`, `Gen` and `g.range(..)` for generators; `windows`, `partitionPoint`, `drain`, `sum`, `andThen`; `Map.getMut`,
`for key, value in &map`; a cast from `[&]T` to `[dyn]T` that copies; `toLeBytes`; `Dir.write(name, text)`, `Dir.read(name)` and
`IoFault`; `<&str>.(c)` for the text of an `as &str` enum value. None of these are in PRELUDE.md yet.
