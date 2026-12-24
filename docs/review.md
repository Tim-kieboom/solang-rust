# Review

The code review of 23 December (at `4816baa`: per-crate findings, architecture, and the answers to the design questions)
has been worked through by the implementation session. It is removed from this file and remains in git history
(commit `5d77351`). What is still open from it is in `docs/TODO.md`: `PositionalStructPattern`, AR8 (side tables), AR9 (gol in the sol
parser), and the removal of `Data{..}` and `union`.

## Code review 2 (24 December, `da8904f..88aaf73`)

**Scope.** This covers 40 commits since the workflow review. They add six crates: `thir`, `typeck`, `mir`, `builder`, `layout` and
`interpreter` (about 8,300 lines plus 4,200 lines of compiler tests). They also give every type node its own span (`c9c9ae3`), which
fixes W4 of the workflow review, and they change the driver and the tester to run `main`. Every source file of the new crates was read.
Findings marked *confirmed* were reproduced by printing the THIR, MIR or run output for a small input in a scratch copy of the repo.

**Gate.** `cargo test --workspace` passes (compiler 357 tests, the rest unchanged), clippy has no warnings, and `cargo fmt --check` is
clean.

**Overall.** This is good work for one afternoon. Each new stage is small and has a printer, and its tests use hand-written expectations,
as AGENTS.md asks. The error type absorbs follow-on faults, so one mismatch gives one fault.

The interpreter never panics the host: every memory access is bounds-checked and becomes a `RunError`. A sol program cannot make the host
read or write outside the interpreter's own memory.

Layout is correct on both pointer widths. It gets alignment, zero-sized types, cycles through pointers and size overflow right.

The weak points are:
- the order in which an assignment is evaluated;
- inference that cannot hold structure, which blocks generics;
- the MIR has none of the drop and scope data the plan asks for "from the first version";
- some problems surface only when the program runs, not as compile faults.

### Bugs (fix now)

| id | where | what | input |
|---|---|---|---|
| M1 | `builder/src/body.rs`, `effect` (`Assign`, `AssignOperator`) | *Confirmed.* The two assignments evaluate in different orders. `=` evaluates the place, then the value. `op=` evaluates the value first, but reads it only after `place_of(left)` has run, so a call in the place can change it. The snapshot that `operands()` takes against this hazard is not used here. | With `bump(r &mut int) &mut int { *r += 1 \n r }` and `mut y := 1`, `*bump(&mut y) += y` gives 4 where right-to-left gives 3, and `*bump(&mut y) = y` stores 2. Both read `y` while `&mut y` is live. |
| Y1 | `typeck/src/body/cast.rs:25` | *Confirmed.* `This.(x)` lowers `This` from `self.this.r#type` instead of the receiver. In a `&this` method, `This` becomes `&Receiver`. In an associated function there is no `this`, so `This` is missing. | `i64::from8(x i8) i64 => This.(x)` and `i64::plus(&this, x i8) i64 => *this + This.(x)` each give `NotYetSupported`. |
| Y2 | `typeck/src/body.rs`, `same_operands` | *Confirmed.* A `never` operand is not accepted as any type, although `coerce` accepts it. | `x := 1 + { return 2 }` gives `MismatchedOperands`. `-{ return }` gives an operator `NotYetSupported`. |
| I4 | `interpreter/src/machine.rs`, `host_call`; `typeck/src/body/cast.rs`, `text_cast_result` | Every `RawPointer` is passed to the host as a byte pointer. The typeck cast accepts `Ptr<T>.(text)` for any `T`. | `write` declared with `b Ptr<i64>` and called with `Ptr<i64>.("hi")` prints "hi" instead of being rejected. |

### Before the next slice

The plan says that retrofitting these touches every pass.
- **M2 (confirmed). Values are written straight into the destination of an assignment.**
  - `p = next(&p)` lowers to `_2 = &_1; _1 = next(_2)`: the call's destination is a place that one of its own arguments borrows.
  - `x = if c { x + 1 } else { 0 }` writes `x` inside the branches.
  - GRAMMAR 5.30 rule 4 ("drops the old value of a after b is evaluated") has no single point where it can happen.
  - The usual approach is to evaluate the right side into a temporary, then move it. That also fixes M1.
- **M3. The MIR has no `StorageLive`/`StorageDead`, no scopes, no cleanup blocks, and no span on a `Local`.**
  - Every edge is `Unwind::Continue`.
  - `for { x := 1 }` assigns an immutable `_1` on every iteration. `_0` and the temporaries of an `if` value are immutable but assigned on several paths. A mutability or initialisation check will misfire on both.
  - Inlined defaults bring the callee's parameter names and spans, from another file, into the caller.
  - Pipeline plan item 7 asks for unwind edges and drops from the first version.
- **Y3. An inference variable cannot contain variables, and `Type::Named(DefId)` has no slot for type arguments.**
  - `&x`, `*x`, `x.f`, `x.m()` and `len()` all force an undecided literal to `int` or `f64` on the spot. So `x := 5\n r := &x\n y u8 := x` is a fault, against GRAMMAR 5.24.
  - Generics (`None`, `Vec.new()`) and enum payloads need structural variables. Both the type model and `unify` have to change first.
- **Y4. The cache of other crates' signatures and aliases depends on the order of the questions.**
  - When a foreign signature is lowered first, its faults are dropped and `Done(ERROR)` stays cached. Naming that alias later gives the error type with no fault.
  - When this crate asks first, the fault carries a span in the other crate.
  - Today only `std` is foreign, and no test uses two user crates. A multi-crate test helper is missing.
- **M5. A body the builder cannot lower is dropped silently.**
  - `Stop::Unsupported` reports no fault, and the run later fails with `NoBody`.
  - Causes include:
    - a struct literal or omitted default from another crate;
    - string-literal patterns;
    - bindings inside `|`;
    - `return` in a default.
  - They are listed in TODO, but each should be a `NotYetSupported` fault at compile time.
- **I6. How `main` is found and run.**
  - `run_main` takes any value named `main`, whether or not it is `pub`. A `main` with parameters, or one returning a struct, compiles cleanly and then fails at run time. GRAMMAR asks for `pub main()` or `main() Res<none, E>`, so these should be compile faults.
  - If any crate lacks MIR, `run_main` returns `None`, and the tester says nothing.
  - The `Option` on `thir`, `mir` and `layouts` in `CrateData` is always `Some`.
- **I7. An unknown `extern "C"` symbol, or one with a signature different from the host's, is found only when the call runs.**
  - It is reported as `UnknownSymbol`, or as a plain `NotSupported`.
  - A declaration that is never called is never reported.
  - The plan says it "is a fault, not a crash". It should be checked when the crate is loaded.
- **I1. The interpreter has no step limit.** `MAX_DEPTH` stops recursion, but `pub main() { for { } }` hangs `cargo run`. A test with a bad loop would hang CI. The plan has fuel in slice 4, but `main` already runs today.

### Smaller

- **I2.** A reference into a returned frame is rejected only if it points past the end of memory. Once a later call has grown the stack, it reads that call's locals. This is known and waits for borrowck, but until then the result is a wrong value, not a fault.
- **I3.** The stack starts at address 0, so the first local is at address 0. That clashes with a future `Ptr.null()` and the null niche of `?Fn`. Reserve the low addresses.
- **I5.** `write` trusts its length. Literals are stored back to back, so `write(1, Ptr<u8>.(a), 5)` with `a := "ab"` prints the next literal as well. This is safe for the host, but the test suite does not cover it.
- **L1.** Layout gives any `&distinct []T` two words, but the interpreter treats only `[]u8` as a slice owner. Both should use one predicate.
- **M4.** `MIN / -1` uses `AssertKind::Overflow`, the same kind as the debug-only `+ - *` checks. A release profile that strips overflow checks would drop it, although GRAMMAR 5.15 says it always panics. It needs its own kind.
- **M7.**
  - The MIR printer prints a bare item name (`'get`, `bump(..)`), so two methods called `get` look the same.
  - Aggregates print positionally (`Counter(0int)`), which is not sol syntax: O117 requires `Type(field: ..)`.
- **Y6.** `dereferenced` peels every reference, so `f(a &&int) int => a + 1` is accepted. GRAMMAR 5.15 (O47) allows only `&` of the primitive.
- **Driver.** `compile_crate` runs the builder and layout even when typeck reported faults. This works today because the error type is absorbed, but it is one more path for a panic later. Consider stopping a crate after a type fault.

### Tests missing

- **Typeck:**
  - `MissingLangItem`;
  - `This` in a cast;
  - a `never` operand;
  - `Ptr<T>` with `T` other than `u8` (rejected);
  - two user crates.
- **MIR:**
  - labelled `break 'outer v` and `continue 'outer`;
  - a value loop assigned to a local;
  - `x /= y` and `x <<= 9u8`;
  - a default that reads earlier parameters (shown in a printout);
  - a guard that writes the scrutinee;
  - assignment order (M1);
  - each cause of an unlowered body, not just one.
- **Layout:**
  - a cycle through a tuple;
  - `[0]A`;
  - zero-sized fields between others;
  - the C types through layout.
- **Interpreter:**
  - `write` with a length past its buffer;
  - a stopped endless loop, once fuel exists.

### For the design session (`docs/TODO.md`, "Design questions")

- The order of evaluation of `place op= value` and `place = value` when the place contains a call (M1). GRAMMAR 4.2 allows such places but sets no order.
- Whether `MIN % -1` panics. The builder checks it, but GRAMMAR 5.15 names only `MIN / -1`.
- What `return` inside a parameter default means (M6). It also needs deciding whether a default may read `this` (Y7): GRAMMAR 5.38 says "parameters declared before it".

### testMol

- `testMol/sol/src/report/test_report.sol:8` starts a statement with `.Some(..)`. Under GRAMMAR 1.2 (O22) that line continues the line before it, so the compiler is right to report `report` as undefined in its own initialiser. The sample, not the compiler, is wrong.
- The fault for this case could say so, instead of the generic "not defined here".
- The other faults in `faults.log` (about 3,000 lines in `sol` and 1,900 in `tally`) are almost all `NotYetSupported` from typeck, or names that the `std` stub lacks (`env`, `Dir`, `IoFault`). These are expected at this stage.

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
