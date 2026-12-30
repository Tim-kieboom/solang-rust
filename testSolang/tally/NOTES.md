# testSolang: tally

A small double-entry ledger library in plain sol that also uses **capabilities** (GRAMMAR section 11, accepted in part
by O178: an `Fs` handed in, an in-memory `Fs` in the tests). It is the test bed for them.

Contracts (section 10) and strictness levels (section 12) are put off until the compiler in sol runs (O177). The
version of this crate that uses them is the hidden package `.tally-contracts`, frozen as it was on 2026-12-30. Here
a precondition is a panic with a message, an invariant is kept by private fields and constructors, and the laws
and property tests are example tests.

| file | package | what it shows |
|---|---|---|
| `src/lib.sol` | root | `pub import` re-exports, a doc test |
| `src/money/money.sol` | `money` | `checkedAdd`, a limited type that makes `/` safe, panics with a message for a caller's bug |
| `src/hash/hash.sol` | `hash` | FNV-1a with `wrappingMul`, where wrapping *is* the algorithm |
| `src/ledger/ledger.sol` | `ledger` | private fields that keep entries balanced, an all-or-nothing `post` |
| `src/period/period.sol` | `period` | a sorted set of periods with a binary search, `impl Ord` |
| `src/combine/combine.sol` | `combine` | a trait whose impls are tested for a unit and for combining both ways |
| `src/export/export.sol` | `export` | `CsvExport(fs Fs, folder str)`: files only through the `Fs` it is handed (11.1) |
| `src/export/test_export.sol` | `export` | tests that take an in-memory `Fs` from the harness (11.5) |
| `tests/test_tally.sol` | black box | the public API |

Smaller things:
- A test helper named `parts` would be hidden by `split`'s parameter `parts` (`ShadowedName`, O136); it is `partsOf`.
- `assertEq` is generic, so a `[&]Period` is not coerced (O139); the tests copy out with `[dyn]Period.(set.periods())`.

## Assumed APIs

`windows`, `partitionPoint`, `drain`, `sum`, `andThen`; `Map.getMut`, `for key, value in &map`; a cast from `[&]T` to
`[dyn]T` that copies; `toLeBytes`; `Fs.write(path, text)`, `Fs.readToString(path)` and `IoError`; `<&str>.(c)` for the text
of an `as &str` enum value. Not all of these are in PRELUDE.md yet.
