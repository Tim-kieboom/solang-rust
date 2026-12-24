# Review

The code review of 23 December (at `4816baa`: per-crate findings, architecture, and the answers to the design questions)
has been worked through by the implementation session. It is removed from this file and remains in git history
(commit `5d77351`). What is still open from it is in `docs/TODO.md`: `PositionalStructPattern`, AR8 (side tables), AR9 (gol in the sol
parser), and the removal of `Data{..}` and `union`.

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
