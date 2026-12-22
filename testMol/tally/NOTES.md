# testMol: tally

A small double-entry ledger library, written to try the **contract proposal** in GRAMMAR.md section 10
(`requires`, `ensures`, `invariant`, `law`, `#[property]`, `implies`, `old`, `result`, `T: const Trait`).
Section 10 is not decided, so this crate is a test of the proposal as much as of sol. It is **not compiled**.

## Layout

| file | package | what it shows |
|---|---|---|
| `src/lib.sol` | root | `pub import` re-exports, a doc test |
| `src/money/money.sol` | `money` | `requires` on `pub` functions (on in release), `ensures` with `result`, `implies` that short-circuits an overflow, a limited type sized by a property test (`Parts`) |
| `src/money/test_money.sol` | `money` | example tests, `#[shouldPanic("requires ..")]`, property tests with no assertions (the contracts are the assertions), `requires` filtering generated inputs |
| `src/combine/combine.sol` | `combine` | a trait with four `law`s; a partial operation (`?This`) and how its associativity law has to be stated |
| `src/period/period.sol` | `period` | `invariant` on two structs, `impl const Ord`, `const` query methods, `old(this.clone())`, a binary search whose `ensures` is the linear scan, the `InvariantLeak` case as a comment |
| `src/period/test_period.sol` | `period` | property tests on a type generated through its `pub` API |
| `src/ledger/ledger.sol` | `ledger` | stacked invariants (`Totals` → `Entry` → `Ledger`), `invariant.test` for the O(entries) replay, `impl const Combine` because an invariant combines, an all-or-nothing `post` stated with `ensures .. implies .. == old(..)` |
| `src/ledger/test_ledger.sol` | `ledger` | a hand-written `Arbitrary` where the derived one would reject almost everything |
| `tests/test_tally.sol` | black box | the public API; `Period.make` where a literal would be `InvariantLiteral` |

## What writing it turned up

Each problem below is now folded into GRAMMAR.md section 10 as a draft decision; the crate follows them.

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
`for key, value in &map`; a cast from `[&]T` to `[dyn]T` that copies; `checkedAdd` returning `?T`. None of these are in PRELUDE.md yet.
