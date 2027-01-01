# Review

Earlier code reviews have been worked through by the implementation session. They are removed from this file and remain in git history:
- code review 1 (23 December, commit `5d77351`);
- code review 2 (24 December, commit `a85b5f2`). How each of its findings was closed is in `docs/TODO-DONE.md` under "Code review 2". M4 was kept on purpose.

## Review of `Map` and `SortedMap` (1 January)

**Scope.** `crates/compiler/standard/src/collections/`: `map.sol` and `set.sol` as committed (`cfec423`); `sortedMap.sol`,
`sortedSet.sol` and `crates/compiler/src/tests/sorted.rs`, still uncommitted work of the implementation session. The tests in
`std_methods.rs`, `hash.rs` and `sorted.rs`, and the hasher of `std.cmp`.

**Verdict.** Both are sound designs and no bug was found. What they lack is API, and for `Map` some cheap speed.

| | correct | speed | API |
|---|---|---|---|
| `Map` | yes | good; hashes keys again and again | basic |
| `Set` | yes | as `Map` | no set operations |
| `SortedMap` | yes | good for small keys; two searches per change | none of the ordered operations |
| `SortedSet` | yes | as `SortedMap` | as `SortedMap` |

**What was checked.**
- `Map` keeps its entries packed in `entries`, with `slots` pointing into them (0 is free, else the place plus one). It uses
  linear probing in a power-of-two table at most 3/4 full, a swap with the last entry on removal, and a backward shift instead
  of deleted-key markers.
  - The steps of `remove` are right.
  - The shift condition in `free` (`map.sol:132`) is right.
  - The 3/4 limit leaves `slotOf` a free slot.
  - The `Hasher` (FNV-1a, then a splitmix finish) mixes the low bits, which linear probing needs.
- `SortedMap` is a textbook B-tree (minimum degree 6: 5 to 11 entries per node). It splits full nodes on the way down an
  insert and fills small ones on the way down a remove, and keeps its nodes in one array, named by index, with a free list.
  - `split` leaves 5 entries and 6 children on each side.
  - The three cases of deletion are right, as are `turnRight`, `turnLeft`, `merge` and the collapse of the root in `remove`.
  - A node is empty when the free list gives it out again.
  - The iterator's stack walks the keys in order.
  - The churn test (300 keys, three levels, inserts and removals interleaved) reaches every case of deletion.

### Speed

- **C1. `Map` stores no hash, so keys are hashed again and again.**
  - `insert` hashes its key twice (`indexOf`, then `place`).
  - `remove` hashes up to three keys, and `free` hashes again every key of the run it shifts.
  - `grow` hashes every key.

  That is cheap for `int` but not for `str`. A hash kept with each entry would spare all of it.
- **C2. `slots` are `uint`;** `u32` would halve the table.
- **C3. `SortedMap.insert` and `remove` walk the tree twice:** a `find`, then the change.
- **C4. `placeIn` compares twice per step** (`<`, then `==` in `holds`), where one `cmp` would do. It counts for `str` keys.
- **C5. `SortedMap`'s `PartialEq` calls `get` for each key,** which is O(n log n). Both are sorted, so walking the two
  iterators side by side is O(n).
- Smaller:
  - `split` and `merge` move entries one at a time with `remove(DEGREE)` and `removeFirst`, quadratic in a node of at most 11;
  - every `iter()` allocates its path stack.

### API

- **C6. `SortedMap` has none of the operations that are the reason for a sorted map:**
  - `first` and `last`;
  - `popFirst` and `popLast`;
  - `range(a..b)`;
  - the nearest key below or above one.

  Without them it is a slower `Map` that iterates in order. tally's `partitionPoint` kind of use wants `range`.
- **C7. `Map` lacks:**
  - an entry API or `getOrInsert` (the counting loop);
  - `retain`, `drain`, and an owning loop;
  - `iterMut` and `valuesMut`;
  - `withCapacity` and `reserve`;
  - building one from an iterator.
- **C8. `Set` and `SortedSet` have no** `union`, `intersection`, `difference` or `isSubset`.
- **C9. `Debug` of `Map` prints its internals,** `Map(entries: [Entry(key: .., value: ..)])`, where `SortedMap` prints
  `SortedMap(1: 10, 2: 20)` and `Set` prints `Set(a, b)`. The three should agree.

### Other

- **C10. The hash seed is fixed,** so chosen keys can all collide (hash flooding). Already planned as `SOL_HASH_SEED`
  ("After v0").
- **C11. No test checks the B-tree's own rules.** The churn test checks the order and the count, not that every node but
  the root holds at least 5 entries and that all leaves are at one depth. A wrong `fill` could leave a tree that still
  iterates right. A check of those rules after each step of the churn test, in the test or in a debug-only function of
  `std`, would catch it.

## Code review 3 (30 December, `88aaf73..2e685b2`)

**Scope.** This covers 239 commits from 24 to 30 December, about 51,000 lines added:
- typeck grew by about 15,000 lines: generics, traits, enums, trait objects, const evaluation, templates, casts, loops, slices and tuples;
- four new crates: `borrowck` (2,200 lines), `mono` (2,100), `llvm` (3,000) and the command `sol` (1,700);
- the fault model with places, notes and fixes, and `explain`.

Five reviewers each read one area and ran their findings on small sol programs, through the interpreter or the built executable, in a scratch copy of the repo. Findings marked *confirmed* were run that way.

**Gate.**
- With `--features compiler/llvm,sol/llvm`, every test passes (compiler 1,085, parser 516, the rest unchanged or small).
- Clippy has no warnings, and fmt is clean.
- On the first run one compiler test failed. It passed on the re-run, while other builds were loading the machine at the time. Probably a timing-dependent test among those that run executables; worth finding.
- The compiler tests take about 7.5 minutes, which is now the slowest part of the routine (see B6, N3 and Y6 for why).

**Overall.** A large amount of solid work.
- **Moves and drops:** drop elaboration with flags, drops during a panic, and drop glue. Every drop-order and unwinding probe gave the right output, with nothing dropped twice and nothing leaked.
- **The LLVM backend is careful:**
  - every check comes before an operation that LLVM treats as undefined;
  - there are no `nsw`/`nuw` flags;
  - shifts are masked;
  - `noalias`/`readonly` go only where the borrow rules guarantee them.
- **No compiler panics:** about 40 hostile inputs to typeck caused none.

The weak spot is **soundness at two levels**, where safe programs compile and then use freed memory:
- **typeck:** the bounds of an impl are never checked where the impl is used;
- **borrowck:** a copy of a `&mut` gets no loan of its own.

Both are the kind of hole that features keep building on, so they come first.

### Unsound: safe code that compiles and fails at run time (fix first)

| id | where | what | confirmed input |
|---|---|---|---|
| Y1 | `typeck/src/traits.rs:459` (`applies`), used by `satisfies` :404, `has_written_impl`, `trait_methods`, `impl_method`, `normalize` | Whether an impl applies is decided by matching its receiver type only. The bounds of its `::where` block are never checked. | `Holder<T>::where T: Named { impl Shown .. }`, then `g<T: Shown>(x T)` called with `Holder(a: Plain(..))`, where `Plain` is not `Named`. No fault; the run stops with `NoBody(Named::id)`. The same happens through `&dyn Shown`. |
| Y2 | as Y1, with `AutoCopy` | `Wrap<T>::where T: AutoCopy { impl AutoCopy {} }` makes `Wrap<[dyn]int>` copy bit for bit. | `w := Wrap(v: xs)`, then `a := w` and `b := w`, then push on `a` and read from `b`: `UseAfterFree`. |
| Y3 | `typeck/src/traits.rs:852` (`same_signature`) | An impl method may require more bounds on its own type parameters than the trait does. | `trait Use { use<U: Area>(..) }` with an impl `use<U: Area + Other>`, called through `T: Use` with a type that is only `Area`: `NoBody`. |
| B1 | `borrowck/src/borrows.rs:267` (`lent`) | Copying a `&mut` counts as a reborrow only when the place is a bare local. A `&mut` copied out of a field (`h.r`) gets no loan of its own, so two copies can live at once. | `a := h.r`, `b := h.r`, `first := &a[0]`, `*b = [dyn]int.[7]`, `println(*first)`: `UseAfterFree`. |
| B2 | `borrowck/src/borrows.rs:984` (`arguments`) | A `&mut` local passed as an argument is checked but gets no loan, so passing the same one twice is not a conflict. | `both(r, r)` with `both(a &mut [dyn]int, b &mut [dyn]int)` that keeps `&a[0]` and then assigns `*b`: `UseAfterFree`. |
| B3 | `borrowck/src/borrows.rs:1160` (`access`) | What a `&mut` parameter points to is not a local, so it never counts as live. Loans stored behind it are not checked inside the body. | `fill(dst &mut [dyn]&'a int, src &'a mut [dyn]int) { dst.push(&src[0])\n *src = [dyn]int.[9] }`: `UseAfterFree` in the caller. |

All six have one shape. Y1–Y3 come from the impl lookup being written six times, none of which checks bounds. A single helper, indexed and checking bounds, fixes them together and also Y6 (see Y7). B1–B3 share the root that a copied `&mut` and loans behind a `&mut` parameter get no loan or liveness of their own. Each needs a test of its own.

### Miscompile and other bugs

- **G1, a C ABI miscompile (confirmed by running).** `llvm/src/function.rs:724` and `lib.rs:419`.
  - Arguments of `extern "C"` calls of 8 or 16 bits get no `signext`/`zeroext` attribute. This affects `i8`, `u8`, `i16`, `u16`, `bool`, `CChar`, `CShort` and their unsigned forms.
  - A C function compiled by clang -O2, `int widen(signed char c) { return c; }`, returns 255 for `-1i8` (gcc's callee happens to widen again).
  - No test calls C with an argument smaller than a word.
- **G2 (confirmed on the executable).** `llvm/src/operator.rs:303`.
  - In the backend, an integer `**` zero-extends the exponent, so `1 ** id(-1)` prints 1 and exits 0. GRAMMAR 5.15 and O157 say a negative exponent always panics.
  - The interpreter stops with `NotSupported`, and `differential::same` silently skips runs that end that way, so the two backends disagree and no test sees it.
  - The MIR builder's check for `**` has no test of the sign either (`builder/src/operator.rs:78`).
- **G3.** Float `**` runs in the interpreter (`powf`) but fails `sol build` ("cannot compile this operator on floats yet"). The message names the `.o` path first, which reads as if the file were the problem.
- **N1 (confirmed).** `mono/src/drops.rs:330-345`. In `drop_parts`, the `Distinct` arm calls `glue_of(inner)` directly and skips the `FixedArray` handling of `drop_value`. A `distinct []int` with its own `Drop` runs that drop and then fails with `NotSupported("dereferencing a slice")`.
- **L1 (confirmed).** `layout/src/program.rs:83-107`. A generic instance that is too large gets no `TypeTooLarge`, because only `InfiniteSize` is reported for instances. `struct Big<T>(a [1152921504606846976]T)` with `Big<u64>` compiles, then fails at run time with "a type without a layout". On the 32-bit target ordinary sizes hit this.
- **Y4 (confirmed).** `typeck/src/traits.rs:581`. `overlaps` does not treat `[N]T` the way `matches` does. `<const N uint> [N]int::impl Count` and `[3]int::impl Count` are both accepted, and `[1, 2, 3].count()` takes whichever comes first.
- **Y5 (confirmed).** `typeck/src/body/generics.rs:83`. An associated type of an impl on a generic type (`H<U>::impl Get { type Item := int }`) is not resolved when it is called through `g<T: Get>(x &T) T.Item`. That gives the false fault "expected `int`, found `T.Item`". It should be normalized once the type is decided.
- **B4 (confirmed, false positive).** `borrowck/src/borrows.rs:430`. Every `Drop` terminator makes the dropped local live. A struct without a `Drop` of its own, but with a field that needs dropping (`Both&(r &mut int, v [dyn]int)`), keeps its references borrowed until the end of scope. `*s.r = 5` followed by `println(y)` gives `BorrowConflict`. Only a type with its own `Drop`, or a generic one, should keep its borrows alive until the drop.
- **S1 (safety, confirmed in a scratch home folder).** `sol/src/clean.rs:11`.
  - `clean` walks up through every parent folder to any file named `Sol.toml`, even one that is not TOML, and deletes the `target/` next to it without saying so.
  - With a junk `~/Sol.toml`, `sol clean` in `~/work/deep` removed `~/target`.
  - It should check that the file parses with an `[info]` table, and print what it removed.
- **F1 (confirmed).** `faults/src/render.rs:150`. A fault at the end of a file that ends with a newline (the most common parse error) shows no caret and loses its main message: `str::lines()` drops the empty last line.

### Design, before it grows

- **Compile time grows faster than the program.**
  - **B6:** borrowck on one body of 3,200 lines takes 23 s, growing roughly as the cube of the size, because `live_before` builds vectors per visit, `Holds` is cloned per edge, and `access` scans every loan.
  - **Y6:** every trait query collects and sorts all impls of all crates. Nested `const for` loops of 60×60 take 28 s, and nothing caps the total of nested unrolls.
  - **N3:**
    - template instances are found in rounds, and each round types the missing instances again and rebuilds the MIR of every crate, `std` included;
    - a runaway template takes 128 rounds (14.5 s for one test);
    - const evaluation monomorphizes the whole program once per constant.
  - **N4:** `needs_drop` and `drop_method` are not cached.
  - Together these explain most of the 7.5 minutes of tests.
- **N3, `std` tied to one program.** Rebuilding `std`'s THIR and MIR with one program's instances ties `std`'s `CrateData` to that program, which rules out caching `std` across builds.
- **N2, impl choice ignores trait arguments.** `mono/src/lib.rs:644-713` takes the first impl whose receiver matches, and `thir::Implementation` does not record the trait's type arguments. As soon as `impl Add<int>` next to `impl Add` is allowed (GRAMMAR 5.15), source order decides which body runs. The priority order of GRAMMAR 5.26 (named, provided, implicit, blanket) is not applied either.
- **G5, target not checked.** Only the pointer width is checked. An x86_64 macOS or Windows host would get Linux assumptions (`write(1, ..)`, LP64 `CLong`) without a word. Refuse anything that is not x86_64 SysV until other targets are built.
- **I1, interpreter heap.**
  - Freed memory is never reused: the 64 MiB cap counts every allocation of the run, and `realloc` always moves.
  - A loop that allocates and frees 1 MB 100 times runs out after about 64 rounds, at run time and in const code. When `malloc` runs out it silently returns null, and the run then stops with `OutOfBounds`.
  - Reuse freed ranges, keeping a set of freed addresses to still catch use after free, or report "heap exhausted" as its own error.
- **Y7, crate size.** Five typeck files are over 800 lines: `body.rs` 1,172, `traits.rs` 943, `items.rs` 930, `body/constant.rs` 885, `body/call.rs` 825.
- **Y8, fault cascades.**
  - An impl missing a method gives `MissingTraitMethod` and also "has no `peri`" at every call.
  - An unknown impl receiver is reported twice, plus once per call.
  - A misspelled bound gives an undefined name and a `NotYetSupported`.
  - `int::impl Clone {}` gives both `OrphanMethod` and `OverlappingImpl`, and a test pins both.
- **D1, half-typed `std` bodies.** `std`'s `NotYetSupported` faults are hidden (`compiler/src/lib.rs:574`), so a program can monomorphize a `std` function whose typing never finished. Mark such bodies as unusable, or report the fault at the user's call.
- **D2, `#[lang]`.** A duplicate or misspelled `#[lang(kind)]` gives no fault: the first one wins, or the item is simply missing.
- **B7, `*dyn`.** `holds_reference` is `false` for `Type::Dyn`. Once `*dyn` is built, an object that holds a view's reference would lose its loans. The rule should be: it may hold a reference unless bounded by `'static`.
- **G4, `CC`.** `CC` with arguments (`ccache cc`, `gcc -m64`) fails with `LinkerNotRun`. PROJECT 2 only says "what `CC` names", so this is a decision. `LinkFailed` drops the exit status. The test helpers have their own copy of the link command, so most tests never run `executable::link`.

### Smaller

- **S2.** `_` is accepted as a crate name (`sol/src/manifest.rs:157`). GRAMMAR 1 makes `_` alone a discard, not an identifier.
- **S3.** `init` and `new` write through a dangling symlink (`new.rs:96` uses `exists()`, then `fs::write`). `OpenOptions::create_new` refuses this and closes the race.
- **S5.** `run --interpret --release` silently ignores `--release`, while extra arguments in the same situation are refused.
- **S6.** Fault paths are absolute, although `project.rs:15` says the folder is kept relative so that output stays short.
- **F2.** Carets drift under wide characters (East Asian, emoji). A span over a tab gets one `^`.
- **F3.** A span over many lines prints every line, with no cap.
- **G6.** The backend declares `write`, `memcmp` and `abort` itself, so a program that declares one of them with other valid C types gets "declared with two signatures".
- **L2.** An enum with values gets a tag sized by its variant count, which holds the variant's index (`layout/src/lib.rs:250`). GRAMMAR 5.21/5.31 say the value is the tag. This is tracked in TODO, but until it is built it should be a `NotYetSupported` rather than a silently different layout.
- **I2.** Const fuel counts MIR blocks, not steps (GRAMMAR 5.29), so the limit moves when the builder or the drop glue changes shape.

### Tests missing

- **Typeck:**
  - the bounds of a `::where` impl at the place of use, through a bound, through `dyn` and through `AutoCopy` (Y1, Y2);
  - method bounds in `same_signature` (Y3);
  - overlap of `[N]T` impls (Y4);
  - an associated type of a generic impl used through a generic function (Y5).
- **Borrowck:**
  - a `&mut` copied out of a field (B1);
  - the same `&mut` passed twice (B2);
  - a conflict behind a `&mut` parameter (B3);
  - drop glue only against an own `Drop` (B4);
  - `&literal` temporaries (B5);
  - one large body as a time guard (B6).
  - `borrows.rs` has 208 lines of tests in all, mostly about locals.
- **LLVM:**
  - C calls with 8- and 16-bit arguments, `bool`, `f32`, `i128`, and small return types (G1);
  - a negative exponent (G2);
  - float `**` (G3);
  - `same()` comparing runs that the interpreter stops early, instead of skipping them.
- **Mono, layout, interpreter:**
  - a `distinct []T` with its own `Drop` (N1);
  - a too-large generic instance (L1);
  - running out of heap, and reuse after `free` (I1);
  - const evaluation on the 32-bit target.
- **Command and renderer:**
  - `clean` with a stray or broken `Sol.toml`, and `clean --project`;
  - a fault at the end of a file, a tab, and a wide character (F1, F2).
- **AGENTS.md:** several tests in `crates/sol/tests/` compare message text: `manifest.rs:21`, `:38`, `:59` and `:103`, `run.rs`, and `cli.rs:18`. Check the `[Name]` of the fault instead, or test `ManifestFaultTag` inside the crate.

### For the design session (`docs/TODO.md`, "Design questions")

- **B5.** `r := &0` and then `println(*r)` is `BorrowOutlivesValue`, because the temporary drops at the end of its statement (GRAMMAR 5.16(2)). That is what the spec says, but Rust users will run into it at once. Decide whether constants are promoted or temporaries are extended.
- Whether an integer `**` with a negative exponent is checked in both backends at run time, or partly at compile time for constants (G2). GRAMMAR says it panics, but neither backend does that today.
- **S4.** Whether `CC` may hold arguments.

### Workflow

- 239 commits in six days, 80 of them on 26 December. That is a pace no human review can keep up with.
- The soundness holes above were all found by short adversarial probes, not by the test suite. Consider adding a habit: after each borrowck or typeck feature, one test that tries to break it (two `&mut` copies, a bound that is not met), next to the test that shows it works.
- A few commit messages break AGENTS.md: `.` (2e685b2, which changes the LLVM tests and `std`), `updated main`, and `commented out most mail.sol`.

## Workflow review (implementation session, 23 and 24 December)

**Scope.** The implementation session ("impl") ran from 23 Dec 16:39 to 24 Dec 15:00, across four transcripts joined by
context compactions. I read its prompts and its 1,432 shell commands, and looked at the 57 commits from `4816baa` to
`c9efc8b`. I re-ran the gate, checked several fixes against the code, and read the new HIR and lowering crates in part.

### 1. Outcome

| measure | before (`4816baa`) | now (`c9efc8b`) |
|---|---|---|
| tests (`cargo test --workspace`) | 1,178 | 1,308, all passing |
| clippy | about 65 warnings | clean |
| `cargo fmt --check` | clean | clean |
| review findings | 7 critical, about 15 major | the ones I checked are really fixed: T1, C1, R1/R2, P1 to P5, A1, AR1, AR3, AR4 |
| new crates | none | `vocab`, `faults`, `hir` (3,221 lines), `lowering` (2,320 lines) |

The work is real:
- **Every fix I checked holds.** `raw_token` now loops `while let Some(ch)`, and collect's `can_see` has no file level.
- **Clippy was mostly fixed, not silenced.** I found only one new `#[allow]` in non-test code, and it gives a reason
  (`ast/src/expression.rs:211`).
- **Review findings became tests.** Typed fault tags (`FaultTag`) replaced the message checks.
- **Design questions went back to `TODO.md`.** The session did not guess at them.

That is a lot of good work for one day.

### 2. What went well in how you steered

- **Small, numbered requests.** "Start P3", "Commit it, then do P4" kept each change narrow, at least during the first
  half.
- **Design pushback in your own words.** "Make bool into an enum", "why is `data` a HashMap and not a VecMap", "I don't
  like abbreviations", "should hir be in sol_ast". Each led to a better API, and the AI would not have raised them
  itself.
- **You noticed patterns across the code.** The `bump() // `.`` comment became `bump_expect`. The `contains("..")` tests
  became typed tags through `define_tagged_enum!`. These are cheap ways to stop a whole class of bug.
- **You asked it to check itself.** "Reread review.md and check each item against the code" made it verify its own
  claims with subagents, and that found real leftovers.
- **Roles stayed separate.** Design, implementation and review each stayed in its own session, the AI was told not to
  edit `GRAMMAR.md`, and grammar gaps went to "Design questions".
- **The rules got written down.** The AGENTS.md updates (`--workspace`, typed tags, and now TDD) mean every new session
  starts with the lessons learned.

### 3. Problems, by importance

**W1. Major: nobody reviews the diffs before they are committed.**
- From 23 Dec 21:53 to 24 Dec 03:15 there are 45 commits, often 2 to 4 minutes apart, mostly answering "Commit" or
  "Commit it, then do the next item".
- Some of them are large:
  - `f3b82ec`: 33 files, +1,796/−1,810.
  - `72a4270`: 24 files.
  - `75d2c54` + `7e4a8a3` + `f75f267`: about 5,000 lines of HIR, printer and lowering in 35 minutes, after 2 am.
- Nothing in the transcript shows the diff being read before "Commit".
- The gate (tests, clippy, fmt) catches broken code, not wrong code. W3 and W4 below are what slips through.
- Fix:
  - Make "show me the diff" (or `git diff --stat` plus the riskiest hunks) part of the routine before "Commit".
  - Or have a review session read each batch before the next starts, as this session did once.
  - Hold a new crate (HIR, lowering) to a small first commit you read, such as only the model or only one desugaring.

**W2. Major: commits span many stages.**
- AGENTS.md says "one stage per commit".
- Late commits are titled `tokenizer, utils, ast, collect, resolve: ..` (`f260a8d`), `tokenizer, utils, compiler,
  parser: ..` (`7de47cd`) and `faults, tokenizer, utils, resolve, compiler: ..` (`0cf28ef`).
- That followed from prompts like "do the remaining review items", which hand the AI an open-ended batch.
- Such commits are hard to review, revert or bisect.
- Fix: ask for one item, or one crate, per request, or tell it to "commit per stage" when you hand over a batch.

**W3. Major: the new lowering stage has almost no tests, and the sample drowns in faults.**
- `crates/sol_hir/lowering` is 2,320 lines, and its own `tests/mod.rs` is empty (1 line).
- Its only tests are 214 lines in `compiler/src/tests/lower.rs`. They match fragments of the printout with
  `text.contains("..")` instead of comparing a whole printout, which AGENTS.md asks for.
- The `hir` crate has 18 tests for 3,221 lines.
- Only you added the TDD rule afterwards (24 Dec 15:00). The HIR and lowering were not built test-first. Under that rule
  they would have started from GRAMMAR's `ok`/`err` lines for `for`, `?`, `.copy` and the generators.
- `testMol/sol/output/faults.log` now lists 90 faults, almost all `UnknownName`:

  | name | faults |
  |---|---|
  | `str` | 22 |
  | `Res` | 19 |
  | `assert` | 13 |
  | `panic` | 12 |
  | `assertEq` | 12 |

  They come from the prelude stub, which only has `PartialEq`, `PartialOrd`, `max` and `min`.
- So the sample no longer shows whether lowering is right. Real faults are hidden among the prelude gaps.
- Fix:
  - Before more lowering, fill the prelude with at least `str`, `Res`, `Option`, `panic`, `assert` and `println`. That is
    the open slice 0 item "the embedded prelude loader".
  - Add whole-printout tests per desugaring in `lowering/src/tests/`.

**W4. Major: lowering faults point at the whole function.**
- The fault for `str` in `pub main() Res<none, str>` is reported at `main.sol:19:0 - 28:1`, which is the whole body
  (`faults.log`).
- Cause: `ast::TypeNode` has no span, so `lower_type(node, span)` (`lowering/src/types.rs:11`) passes the caller's span
  down to every nested type (`types.rs:139`).
- Fix: give AST type nodes a span (a `Spanned<TypeNode>`) before more stages depend on them.
- This is a gap in the AST, but it was the AI's job to notice it while building lowering on top of it.

**W5. Minor: lowering was built on an open question.**
- `docs/TODO.md:81` lists AR8 as open: the AST has expression ids, so should resolve stay a separate stage that writes a
  side table?
- Commit `f75f267` was then built as "resolve and lowering in one pass", following the pipeline plan, which still says
  "the AST has no expression ids".
- That is a defensible choice, but it was made silently while the question was open. AGENTS.md says "build nothing on a
  guess".
- Fix: answer AR8 in the design session, and update the plan's sentence either way.

**W6. Minor: edits go around the editor.**
- Of 1,432 shell commands, 409 edited files with inline Python `replace` scripts, 172 with `sed -i` and 5 with `perl -pi`.
  The Edit tool was used once.
- Renames were done by regex over whole files (`s/\bDeref\b/Dereference/g`, `s/\bargs\b/arguments/g`).
- One step did `rm -rf ./*` inside `crates/sol_ast/parser/src` and restored it from a copy in `/tmp`.
- The tests show nothing was lost. But:
  - edits made this way never appear as reviewable diffs in the app;
  - a regex rename can hit comments and strings;
  - the `rm -rf` was one typo away from losing uncommitted work.
- Fix: have the session use the Edit tool for code changes, and `git mv` or rust-analyzer renames. Its scratch files
  belong in its scratchpad, not `/tmp`.

**W7. Minor: frequent context compactions.**
- The session was compacted about 8 times in 22 hours.
- After a compaction, short prompts like "do the remaining review items" or "Commit" rely on the summary. That is how
  batches grow and how scope gets lost.
- Fix: start a fresh session per phase (review fixes, HIR model, lowering), with a one-paragraph brief that names the
  `TODO.md` item.

### 4. Suggested routine

1. One `TODO.md` item or one review finding per request, named exactly ("do P4", not "do the remaining items").
2. The AI writes the failing test first and shows it failing (now in AGENTS.md).
3. It makes the change and runs the gate.
4. You read the diff, or at least `git diff --stat` and the core hunks. Ask "explain the riskiest part of this diff"
   when it is large.
5. Commit one stage, then move to `TODO-DONE.md`.
6. After each batch of about 5 to 10 commits, or a new crate, run a review session over `git log -p <from>..HEAD`.

### 5. Next steps

1. Fill the prelude (W3), so the sample shows real faults again.
2. Add spans to AST type nodes (W4).
3. Add whole-printout tests for each lowering desugaring (W3).
4. Decide AR8 in the design session (W5).
5. Only then continue with typeck.
