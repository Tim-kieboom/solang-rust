# Code review: the sol compiler

Date: 2026-12-23, at commit `4816baa` (master). Scope: every crate under `crates/` (about 40k lines). The review follows
`docs/Guideline PROMPT REVIEW.md` and `docs/Guideline PROMPT CODE.md`, and checks the code against `GRAMMAR.md` and
`docs/compiler-pipeline-plan.md`. No code was changed.

Findings marked **[probe]** were reproduced by running real input through the code in a scratch copy, outside the
repository. Findings marked **[read]** come from reading the code carefully, without running it. Findings marked
**[unverified]** are plausible but were not confirmed.

## 0. State of the build

| check | result |
|---|---|
| `cargo build` | passes, with 1 warning: the unused import `list` at `parser/src/expression/mod.rs:26` |
| `cargo test --workspace` | all 1,178 pass (parser 448, tokenizer 178, utils 162, resolve 145, collect 109, compiler 80, ast 56) |
| `cargo test` (as written in AGENTS.md) | **runs 0 tests**. `default-members = ["crates/tester"]` limits it to `tester`, which has no tests |
| `cargo clippy --workspace --all-targets` (nix shell) | **about 65 warnings**: 17 `result_large_err`, 7 `write_with_newline`, 6 `wrong_self_convention`, 5 `declare_interior_mutable_const`, and others |
| `cargo fmt --check` | clean |

**Major, process.** AGENTS.md says that `cargo test` covers "every crate" and that clippy must pass before every commit.
Neither is true. As a result, the gate the agents rely on catches nothing.

**Fix:**
- Change AGENTS.md to `cargo test --workspace`, or add the library crates to `default-members`.
- Make clippy clean once, then keep it clean.

## 1. Summary, ordered by severity

| # | severity | area | finding |
|---|---|---|---|
| 1 | Critical | tokenizer | The lexer loops forever when an identifier is followed by an invalid UTF-8 byte [probe] |
| 2 | Critical | collect | Visibility is still file-level: same-named items in two files of one package are not `DuplicateItem` [read] |
| 3 | Critical | parser | Error recovery consumes the enclosing `}`, so one bad statement loses the whole function and the next item [probe] |
| 4 | Critical | parser | Variant blocks are accepted in `if`/`for`/`match` conditions, which GRAMMAR 5.4 forbids [probe] |
| 5 | Critical | parser | Classifier rule 5 makes `f(x) * y` / `f(x) & y` a function declaration [probe] |
| 6 | Critical | parser | `skip_type` has drifted from `starts_type`: `&&T`, `**T` and `Fn(A) R` types break declarations [probe] |
| 7 | Critical | parser | Struct update `..expr` in calls is rejected and dropped; destructuring does not follow O117 [probe] |
| 8 | Major | resolve | A re-exported glob beats an explicit re-export when it comes earlier in the source [read] |
| 9 | Major | resolve | Two re-exported globs that offer the same name pick the first, with no `AmbiguousName` [read] |
| 10 | Major | resolve | Glob lookup has no memoisation, so cyclic globs can take exponential time [read] |
| 11 | Major | resolve | A path cannot go through a re-exported package (`extern.lib.visualize.X`) [read] |
| 12 | Major | compiler | Faults from `std` are shown against user files, because `FileId`s overlap across crates [read] |
| 13 | Major | compiler | `std` never runs `check_imports` / `attach_members`, so its faults are dropped [read] |
| 14 | Major | ast | The printer drops parentheses: `&(a + b)` prints as `&a + b`, `(&x).len()` as `&x.len()` [probe] |
| 15 | Major | collect | Duplicate members (fields, variants, methods) are never checked [read] |
| 16 | Major | collect | `DefMap` never receives impl blocks, so `impls()` is always empty [read] |
| 17 | Major | tokenizer | The line counter drifts after a raw newline inside a char literal or an escape [probe] |
| 18 | Major | tokenizer | An unterminated `/* ..` comment silently ends the file [probe] |
| 19 | Major | utils | `VecMap` / `BiMap` / `VecSet` serde does not round-trip [read] |
| 20 | Major | utils | `Display` of a fault reads from disk and can panic [read] |
| 21 | Major | parser | Tuples skip the `list` helper (no `NewlineBeforeCloser`); `mut f()` is a warning, not a fault (O118); attributes are dropped silently [probe] |
| 22 | Major | tests | About 36 parser tests assert on message text, and about 66 only check `!faults.is_empty()` [read] |

The sections below give each crate's findings with locations and fixes. Several findings are really questions about the
grammar (marked **design question**). Per AGENTS.md, they belong in `TODO.md` under "Design questions found while
implementing" and should not be fixed on a guess.

---

## 2. tokenizer

### Critical

**T1. The lexer loops forever on an identifier followed by invalid UTF-8.** [probe]
- Where: `tokenizer/src/lexer/mod.rs:280-290` (`raw_token`). Guideline: Correctness.
- Cause: when the next byte is invalid, `peek_char()` returns `None` and `is_end()` stays false.
  `unwrap_or(self.current)` then supplies the previous identifier letter. `next_char()` returns `None` without
  advancing, so the loop never ends.
- Reachability: `check_utf8` (`mod.rs:83-87`) records a fault but does not stop lexing. `DiskFileSystem` passes raw
  bytes (`compiler/src/file_system/disk.rs:38`). So one bad byte in a `.sol` file hangs the compiler. `b"ab\xff"`
  hangs at 100% CPU.
- Fix: loop with `while let Some(ch) = self.peek_char() { .. }`. Better: once `check_utf8` succeeds, convert the source
  to `&str` and drop the hand-written `char_at` decoder; on failure, stop after the fault. Add a regression test.

### Major

**T2. The line counter drifts after a raw newline read through `next_char`.** [probe]
- Where: `lexer/string_char.rs:348,363` (`parse_char`), `:427` (`parse_hex_escape`), `:460` (`parse_unicode_escape`).
- Cause: `next_char` never calls `track_newline`, so every later span is one line too low.
- Inputs that show it: `a '\n'\nc` (a raw newline in a char literal) reports `c` on line 2 instead of 3, and so does
  `"\x<newline>"\nc`.
- Fix: read through one helper that tracks newlines. Add tests that check line numbers.

**T3. An unterminated `/* ..` comment silently swallows the rest of the file.** [probe]
- Where: `lexer/mod.rs:320-321`.
- `a /* x` gives `a` and `EndFile`, with no fault. The test `unterminated_block_comment_ends_the_file` locks this in.
- GRAMMAR names no fault for this case. **Design question**: add one, such as `UnterminatedComment`.

### Minor

- **Misleading fault for an escape that eats the closing quote.** `"\x" b` gives `UnterminatedString`, and recovery
  continues on the next line. Stop parsing the escape at `"`.
- **A trailing `_` on a number is not a fault.** `1_` lexes as `Uint(1)` followed by the identifier `_`
  (`number.rs:47-54`) [probe].
- **Dead branch.** `mod.rs:183-184` can never run (`len_utf8() > 0`). If it did, it would print a byte as a decimal
  number.
- **Bool parameters.** `scan_escaped(bytes: bool, ..)` and `parse_escape(bytes: bool, ..)` should take an enum,
  `StringMode::{Text, Bytes}`.
- **Typo.** `ParseError::MoreThenOneDot` should be `MoreThan..`. `NumberValue::Int` handling in `finish_number`
  cannot be reached.
- **Latent bug in `pop_front_doc_at`.** `buffer.rs:80-83` pops the front doc comment and then returns `None` when
  `target > position`, which loses that doc comment. Peek, then pop. `front_doc` takes `&mut self` and its comment
  says "Removes", but it only peeks.
- **Visibility.** `TokenBuffer`, `Lexer`, `Lexer::{is_end, save_snapshot, load_snapshot}` and the fields of
  `TokenFault` are `pub`. Only `Cursor` (and the legacy `TokenStream`) needs them, so `pub(crate)` is enough.
- **A `const` that should be a `static`.** `const MAX_SYMBOL_LEN: LazyLock` (`symbol.rs:10`) builds a new lock at
  every use.

### Tests

- Inline `mod tests` remain in `lib.rs:212`, `cursor.rs:230` and `source/fs_provider.rs:83`.
- `lexer/tests.rs` (1301 lines) covers three source files. Split it into
  `lexer/tests/{mod,number,string_char}.rs`.

---

## 3. utils

### Major

**U1. Serde formats do not round-trip.**
- `VecMap` serializes `Some(self.vec.len())` as the map length (`collections/vec_map.rs:406`). That count includes the
  empty slots, but only the entries are written. JSON ignores the length; length-prefixed formats such as bincode
  would produce corrupt output. Use `self.len()`.
- `BiMap` derives `Deserialize`, which expects two fields, but its hand-written `Serialize` writes one map
  (`bimap.rs:13` versus `:112-122`).
- `VecSet` serializes as a tuple but deserializes a sequence (`vec_set.rs:138` versus `:154`).
- All three are latent today. Add a round-trip test for each.

**U2. `Display` of a fault reads the source from disk and can panic.**
- Where: `fault/mod.rs:178-179` (`display_snippet`).
- A failed read becomes `fmt::Error`, which makes `to_string()` panic.
- Fix: pass the source text in, or print the fault without the snippet when the read fails.

### Minor

- **Carets may be one column off** [unverified]. The lexer's columns are 0-based, but `fault/mod.rs:236-240` treats them
  as 1-based (`max(1)`, `start_col - 1`). A one-character token at column 0 may get no caret. A snapshot test would
  settle it.
- **`Precedence::increment` overflows on `NONE`** (`utils/src/lib.rs:29`). Use `checked_add` or `saturating_add`.
- **`VecMap` API problems:**
  - `vec` is a `pub` field, so any caller can break the map's invariants.
  - The doc of `get_or_default` says it returns a mutable reference; it does not.
  - `get_or_default` and `get_mut_or_default` call `expect`.
  - `cap()` returns the length, not the capacity.
  - `extend` takes `Iterator` instead of implementing `Extend`.
- **`const SharedStr::EMPTY: LazyLock`** (`shared_str.rs:11`) allocates an `Arc` at every use. Make it a `static`.
- **`utils::source` is dead.** `FsProvider` and `MemoryProvider` filter on `.mol` files and are used nowhere else; the
  compiler now does discovery itself. Remove the module.
- **`error::relative_to_project` probes the disk on every internal error.** Its result depends on the working
  directory.

### Tests

These files break the guideline's placement rule (a `tests/` submodule):
- `span_tests.rs`, `visualize_tests.rs` (pulled in with `#[path]`),
  `collections/{bimap,id_arena,shared_str,vec_map,vec_set}_tests.rs` and `array/{arr,rc_arr}_tests.rs`.
- `vec_map_tests` and `vec_set_tests` are also declared `pub mod` (`collections/mod.rs:15-20`).

---

## 4. parser

The architecture follows `PARSER_DESIGN.md` well:
- one `Abort` channel, with every fault recorded once;
- a classifier that never consumes tokens, so there is no backtracking;
- a `Progress` guard on every loop and a `Depth` guard on recursion;
- `deny(unwrap_used, todo, unreachable)` holds.

The problems are in the details of the grammar.

### Critical

**P1. Recovery eats the enclosing `}`.** [probe]
- Where: `support/recover.rs:418-445` (`skip`).
- `main() {\n x := ) (\n}\nnext() {}` loses both `main` and `next`. The stray `(` raises the depth, the block's `}`
  lowers it again and is consumed, and `next` is then parsed as a nested function.
- Fix: keep a stack of open-bracket kinds. A mismatched closer, or a `}` at depth 0 in `Scope::Block`, ends recovery
  without being consumed.

**P2. Variant blocks are accepted in `if`/`for`/`match` conditions.** [probe]
- Where: `expression/mod.rs:258, 308-319`.
- `if opt.Some{it > 0}.else{ false } { go() }` parses with no fault, although GRAMMAR 5.4 / O102 lists it as `err`.
- `variant_block_follows` ignores the `StructLiterals::Forbidden` context, so `if c == Color.Red{` is misread too.

**P3. Classifier rule 5 fires too early.** [probe]
- Where: `support/classify.rs:184-189` (`after_parens`).
- `f(x) * y` and `f(x) & y` give `ExpectedType` + `ExpectedFunctionBody`, and the statement is lost.
- GRAMMAR 6 rule 5 says "a type-start (and then `{`/`=>`)". After `skip_type`, also require `{`, `=>` or `where`.

**P4. `skip_type` has drifted from `starts_type`.** [probe]
- Where: `classify.rs:267-312` versus `ty.rs:14-30`.
- `x &&int := y` and `p **int := q` give `DeclareTargetNotPattern`.
- `f() **int { q }` gives `ExpectedItem`.
- `cb Fn(int) int := f` gives `ExpectedStatementEnd`.
- Fix: teach `skip_type` about `&&`, `**`, `Fn(..) R` and `async`. Add a table test: whenever `starts_type(t)` is
  true, `skip_type` must succeed.

**P5. Struct update and destructuring are out of date.** [probe]
- `Data(text:, ..other)` (a GRAMMAR 5.7 `ok` example) gives `PositionalAfterNamed`, and `..other` disappears from the
  AST (`expression/mod.rs:721, 743-749`).
- `Data(a: 1, .., b: 2)` is accepted, although `..` must come last.
- `Run(result:, ..) := run()` (`ok`) is rejected.
- `Wrapper(x) := w` (`err`) is accepted.
- `{a, b} := t` is accepted, but rule 7 says a leading `{` is always a block.

**P6. `**` at the start of a line joins the previous line** (`expression/mod.rs:166-174`, `:521`). [probe]
- GRAMMAR 1.2 lists `**` and `&&` as binary-only operators that continue a line. The parser also accepts `**x` and
  `&&x` as prefix operators.
- **Design question**, not a code fix.

### Major

- **Tuples and named tuples skip the `list` helper** (`primary.rs:623-653, 810-835`). `(1,\n 2\n)` gives no
  `NewlineBeforeCloser`, and there is no recovery per item [probe].
- **`mut add()` is only a warning** (`item/function.rs:253-263`). O118 makes it a fault, and the tests at
  `item/tests/function.rs:85-89` lock in the old behaviour [probe].
- **Attributes are dropped silently.**
  - `#[a]\nimport std.io` gives no fault (`item/mod.rs:57-59`, `item/function.rs:524`; the `bool` result is ignored).
  - `statement()` reports `MisplacedAttribute` for the same input [probe].
- **The closure-parameter scan is fooled by a nested `=>`.**
  - Where: `statement/mod.rs:245-265`.
  - `Fn{ sq(x int) int => x * x\n sq(it) }` loses the whole declaration [probe].
  - The scan also walks the whole closure body. Use the classifier instead.
- **Tests check messages.** About 36 assertions use `contains("..")`, and about 66 only check `!faults.is_empty()` or
  a count. AGENTS.md says to name the fault kind.

### Minor

- **Weak types and too many parameters:**
  - `function_rest` takes 7 parameters, including `is_async: bool`.
  - `finish_declaration(.., has_invariants: bool)` and `variant_access(.., map: bool)` take bool flags.
  - `this_parameter` encodes token roles as `i8` constants.
- **`Cell<bool>` in `call_args`** (`expression/mod.rs:352`) only works around the `ends_list: impl Fn() -> bool`
  signature. Have the item closure return an enum instead.
- **Spans:**
  - `jump_expression` covers only the keyword.
  - `labeled_expression` starts at the `:`.
  - `EmptyGenericParameters` and `ThisNotFirstParameter` point at the token after the construct.
- **Duplication:**
  - `IS_PRECEDENCE = 4` copies the AST table.
  - `is_close` and `is_closer` exist twice (`recover.rs`, `list.rs`).
- **Dead code:**
  - `recover_item` is always called with `|_| true`.
  - `let is_item_start = true`.
  - `.map_err(|abort| abort)`.
  - The unreachable `else` in `bracketed_generator`.
- **Token clones in hot lookahead.** `touches_previous`, `at_view_cast`, `at_array_type_cast`,
  `fold_negative_literal`, `postfix` and `primary_expression` clone tokens. Compare spans or borrow instead.
- **Double fault.** `list` reports `NewlineBeforeCloser` after recovery has already reported a fault.
- **`MAX_ANGLE_SCAN = 64`** silently turns a long generic argument list into a comparison.
- **`generic_args_follow` accepts `{`.** That belongs to the old struct literal syntax.
- **Test helpers.** `tests/utils.rs` (864 lines) has its own simplified `primary`, so expression tests never exercise
  the condition restriction. Route those cases through `parse_file`.

---

## 5. ast

### Major

**A1. The printer drops needed parentheses.** [probe]
- These print wrongly, and the output parses back into a different tree with no fault:

  | source | printed as |
  |---|---|
  | `&(a + b)` | `&a + b` |
  | `*(a + b)` | `*a + b` |
  | `(&x).len()` | `&x.len()` |
  | `(*p).x` | `*p.x` |
  | `(a..b).len()` | `a..b.len()` |
- Where: `visualize/expression.rs:221-230`. `Ref` and `Deref` call `v.expression` instead of `v.operand`, and
  `operand` (`:692-701`) only adds parentheses around `Binary`, `Unary` and `Is`.
- Fix: add `Ref`, `Deref`, `Range`, `Return` and `Break` to `operand`, or drive it from a precedence table. Add
  parse → print → parse round-trip tests; none exist today.

### Minor

- **Legacy nodes TODO.md wants removed are still used:**
  - `ExpressionKind::Struct(StructLiteral)` and `StatementKind::Union`.
  - `ImportTarget::Items { this: bool }` (removed by O101).
  - `ImportRoot::Local { up }`, whose `up` is ignored by `denotes_child_package`.
  - `StatementKind::Import`, which carries no data.
- **`Declare` holds state twice.** It has both `is_public: bool` and `visibility: Visibility` (`statement.rs:46-52`),
  and the two can drift apart. Remove the bool.
- **`error.rs` (520 lines) is about 30% dead:**
  - `TryError`, `TryResult`, and the `ResultTry*` / `ToResult` traits are used nowhere.
  - `PathError` belongs in `compiler`.
  - `Todo(String)` is string-typed.
  - Typos: "expected on of", "symbool", and the fault name `ConinueWithValue`.
- **`Crate::default` is only half set up.** `root` stays `IdAlloc::error()` and the package's `crate_id` stays
  `CrateId::ERROR`. `Crate.root`, `Crate.packages` and `ast::Package` are not read anywhere.
- **Bool fields where enums would be clearer:**
  - `Ref.mutable` (a `Mutable` enum already exists).
  - `Range.inclusive`, `Is.negated`, `VariantAccess.map`.
  - `Closure.is_async` / `Closure.is_move`, `Task.blocking`, `Spawn.parallel`.
  - `view`, `distinct` and `is_const` on declarations, and `rest` in four places.
- **One huge test file.** `visualize/tests.rs` (1430 lines) should be split by area.

---

## 6. collect

### Critical

**C1. Visibility is still file-level.** [read]
- Where: `collect/src/definition.rs:139-149`, `builder.rs:404-412` and `607-615`, `walk.rs:203-226`.
- What GRAMMAR 2 says: "no modifier = **the package** … There is no file level". Two items with the same name in one
  package are `DuplicateItem`.
- What the code does:
  - `Visibility::Private` means "this file" (the doc comment still mentions `pub(this)`).
  - `duplicate_items` only reports a pair that `sees_each_other`. So two unmodified `helper` functions in `a.sol` and
    `b.sol` are not a fault.
  - A method block in one file cannot attach to an unmodified type declared in another file.
- Tests that lock in the old rule: `tests/duplicates.rs:46` (`two_private_items_in_different_files_do_not_clash`) and
  `tests/walk.rs:242, 384`.
- Fix:
  - Treat `Private` (and the leftover `PubThis`) as package level.
  - Report every name with more than one entry per package and namespace.
  - Drop `sees_each_other` and flip those tests.
  - `resolve/src/scope.rs:126` still handles `PubThis` too.

### Major

- **Duplicate members are never checked.** Two fields `x`, two variants, or `Point::area` in two method blocks are all
  accepted (`builder.rs:338-346`, `walk.rs:101-150`). The pipeline plan leaves "DuplicateItem covers members" open:
  **design question**.
- **The `DefMap` never gets impl blocks.**
  - `StatementKind::Impl(_) => {}` (`walk.rs:128`) records nothing, and `define_impl` is never called.
  - So `impls()` is always empty, and methods in `Point::impl Trait { .. }` get no ids.
  - The crate docs (`lib.rs:4-5`) say otherwise.
  - Fix: record impls, or remove `DefKind::Impl`, `define_impl` and `impls()`.
- **Panics on API misuse.** `expect`/`assert!` at `builder.rs:63, 339, 373, 385`, and indexing at `map.rs:110` and
  `builder.rs:438`. Split `DefKind` into `ItemKind` / `MemberKind` / `Impl` so the wrong call cannot compile.

### Minor

- **`tests/` and `src/tests/` both become the package `["tests"]`** (`builder.rs:451-465`), so lookups return whichever
  came first [unverified whether `src/tests` is legal].
- **Unneeded clones and repeated work:**
  - `self.push(new.clone(), ..)` (`builder.rs:320`) clones the whole `NewDefinition` only to read two fields.
  - `package_path()` is computed twice.
  - The duplicates are sorted twice.
  - `sort_by(|l, r| l.cmp(r))` is the same as `sort()`.
- **Too much `pub`.** `DefId { pub krate, pub index }` and all fields of `Definition`, `Package` and `DefPath` are
  public and mutable. Use `pub(crate)` with getters.
- **Quadratic loop.** `package_item_clashes` is O(packages × definitions). It is fine at today's size.

---

## 7. resolve

### Major

**R1. A re-exported glob beats an explicit re-export.** [read]
- Where: `scope.rs:282-314` (`exported_unguarded`).
- One loop walks the `pub import` records in source order and returns the first hit, whether it is explicit or a glob.
  With `pub import .a.*` before `pub import .b.{X}`, `X` resolves to `a.X`.
- This breaks the plan's "explicit import beats glob" rule. Fix: make two passes, explicit bindings first.

**R2. Ambiguous re-exported globs pick the first.**
- `scope()` (`:182-204`) faults `AmbiguousName` when two globs offer different items.
- `exported_unguarded` returns the first glob hit instead.
- Fix: collect and deduplicate the hits the same way.

**R3. Glob lookups have no memoisation.**
- Where: `scope.rs:236-261`.
- Cycle detection only looks at the current DFS stack, and a fresh `Lookup` is built per name.
- With n packages that glob re-export each other, a name that is in none of them visits every simple path.
- The plan's "glob fixpoint" is not built. Fix: memoise per `(crate, package, slot, name, viewer)`.

**R4. A path cannot go through a re-exported package.**
- Where: `path.rs:157-168, 287-291`, `scope.rs:413-422`.
- Walking a path only follows `child_package`. So after `pub import .tools.visualize`, `extern.lib.visualize.X` faults
  `UnknownPackage`.
- Fix: fall back to `exported(.., Slot::Package, ..)`, or record the limit as a design question.

### Minor

- **A broken glob poisons the whole file.** `self.glob_target(from, record)?` (`scope.rs:187`) returns the glob's
  `UnknownPackage` for every later name, prelude names included. `attach_members` then reports it again. Skip an
  unresolved glob during lookup.
- **Hidden re-exports are still bound.** `bind` runs before the `visible` check (`:298`), so a broken
  `pub(crate) import` in another crate leaks its fault to viewers who cannot see it.
- **Fault deduplication is unreliable.** `dedup_by` only removes neighbours, and the sort key ignores the kind
  (`:497-506`). It also compares `kind.to_string()`, which allocates. Derive `PartialEq` and sort by `(span, kind)`.
- **A missing crate is hidden.** `path.rs:150`: `crates.get(krate).unwrap_or(current)` falls back to the current crate.
- **Unrelated receivers can merge.** `attach.rs:229-237`: `receiver_text` returns `""` for an unexpected shape, so
  unrelated receivers merge into `Owner::Structural("")`.
- **Weak types:**
  - `owner_of` returns `(Owner, String, bool)`.
  - `ImportResolution::record: usize` should be a newtype.
  - `Lookup::exported` and `find_item` take 7 parameters (`#[allow(clippy::too_many_arguments)]`).
- **Linear lookups.** `Attached::members_of` allocates and scans every attachment on each path segment, and `scope()`
  scans every import of the crate for each name. Index them.
- **Stale doc.** `attach.rs:44` says `Attached` holds faults; it does not.
- **Design question:** may a crate-local alias of a foreign type carry `pub` methods? Today it escapes `OrphanMethod`
  (`attach.rs:218`).

---

## 8. compiler

### Major

**K1. `std` faults are shown against the wrong file.** [read]
- `Span` carries only a `FileId`, and file ids are per-crate. `std` is parsed first, so its ids overlap the user
  crate's ids.
- The tester shows every fault with `root_crate().files` (`tester/src/main.rs:186-190`, `compiler/src/fault.rs:320`).
  A `std` fault therefore points at a user file.
- Fix: put a `CrateId` in `Span`, or in `CompileFault`.

**K2. `std` is never checked.** [read]
- `load_standard` (`lib.rs:85-94`) parses and collects `std` but never runs `check_imports` or `attach_members` on it.
- `standard_attached` throws its faults away (`attach.rs:118-119`), and the result is recomputed on every call.
- So the test `the_embedded_source_of_std_is_free_of_faults` gives false confidence.
- Fix: check `std` once in `load_standard` and keep its `Attached`.

### Minor

- **Loading `std` twice leaves an orphan crate.** A second `load_standard` adds and parses a crate before `add_crate`
  rejects it. Check `by_name` first.
- **`standard.rs:12-41` lists the `std` files by hand.** A new file under `standard/` is silently left out. Add a test
  that compares the list with the directory, or generate it in `build.rs`.
- **Symlinks:**
  - `is_folder` uses `Path::is_dir`, which follows symlinks, although the doc says symlinks are never followed
    (`discover.rs:194`).
  - One bad directory entry drops the whole folder (`disk.rs:41`).
- **`Compiler::resolve(def_map, krate)` takes a redundant id.** A mismatch would check the wrong crate. Use
  `def_map.krate()`.
- **`parse.rs:80-82` silently skips a file** when `get_crate_mut` fails.
- **`MissingCrateRoot` has no path**, so the user cannot tell which crate it is about.
- **`ParsedFile` and `ParsedCrate` fields are all `pub`.**
- **Thin snapshot coverage.** There is one snapshot (`simple_def_map`), and it covers collect only. Add one for the
  resolve printout.

---

## 9. tester

Minor:
- **It always exits with status 0** (`main.rs:161-171`), so scripts and CI cannot detect faults. Return
  `ExitCode::FAILURE` when there are faults.
- **`const MOL_PROJECT_PATH: LazyLock`** (`main.rs:147`) should be a `static`.
- **`compiler.resolve(def_map.clone(), root)`** clones the whole `DefMap` only so it can be printed afterwards.
  Read it back from `compiler.crates()`.
- **The token printout tokenises again.** It throws away the faults it collects, and its `?` stops all later printouts
  when one file fails (`visualize.rs:60-73`).
- **`force_get` in the file-name closures** (`visualize.rs:16,30`) can panic.

---

## 10. Architecture

### The shape today

```
utils ◀── tokenizer ◀── ast ◀── parser
                          ▲  ◀── collect ◀── resolve
                          │                     ▲
                       compiler ────────────────┘  (driver: discover, parse, collect, resolve; std loader)
                          ▲
                       tester  (also depends on tokenizer, parser, ast, collect and resolve directly)
```

The data flow is:
- **files:** `FileSystem` → `discover`.
- **parse:** `parse_file` → `ast::Crate`. The crate holds per-crate arenas for expressions, statements, functions,
  types and bodies, plus files and faults.
- **collect:** `collect_crate` → `DefMap`, one per crate.
- **resolve:** `Crates` (name → `DefMap`) → `Resolver`, which checks imports, resolves paths and attaches members.

The verdict: the stage split is the one `docs/compiler-pipeline-plan.md` decided, and it is sound for slice 0.
- The crate graph is acyclic.
- Each stage has its own fault type and its own printer.
- Ids are deterministic.
- Imports resolve lazily per name.
- The resolver works over a map of crates, so adding dependencies later only touches the driver.

The problems are at the seams between stages. They cost little to fix now and much more once HIR, typeck and MIR are
built on top. Most of the bugs in sections 2 to 9 trace back to one of the points below.

### Major

**AR1. Ids are crate-local, but spans do not say which crate.**
- `Span { path: FileId, .. }` (`utils/src/span.rs:14`) indexes `ast::Crate.files`, an arena per crate. `DefId` carries
  its `krate`; `Span` does not.
- This is the root cause of K1, where a `std` fault points at a user file. Every later stage (HIR, THIR, MIR) copies
  spans and adds crates, so it will spread.
- Fix: one `SourceMap` owned by the driver, with global `FileId`s (as rustc does). Each `Crate` then keeps only the ids
  of its own files. Do this before HIR exists.

**AR2. The same rule is implemented in two places, and each pair has drifted.**

| rule | first copy | second copy | resulting bug |
|---|---|---|---|
| visibility | `collect::Definition::is_visible_to` | `resolve::scope::reexport_visible` | both still have file level (C1) |
| what starts a type | `parser/ty.rs` `starts_type` | `parser/support/classify.rs` `skip_type` | P4 |
| operator precedence | `ast` `BinaryOperatorKind::precedence` | `parser` `IS_PRECEDENCE`, and the printer's `operand` | A1 |
| the closer of a list | `recover.rs` `is_close` | `list.rs` `is_closer` | (none yet) |

Fix: give each rule one owner, and have the other stage call it. Where a second copy is unavoidable, such as the
classifier's cheap skip, add a test that checks the two agree: a table test, or the parse → print → parse round trip.

**AR3. The driver is a sequence of calls, and `std` takes a different path.**
- `Compiler` offers `parse`, `collect`, `load_standard` and `resolve`, and the caller (the tester) has to sequence them.
- The root crate is implicit (`ast_context.root_crate()`).
- `resolve(def_map, krate)` takes the id twice.
- `std` is parsed and collected, but never import-checked (K2).
- `Attached` is recomputed and thrown away.
- Results go back to the caller by value, so the tester clones the `DefMap` to print it.
- Pipeline plan point 6 wants memoized queries per item (`typeOf(def)`, `hir(def)`, `mir(def)`) for typeck and const
  evaluation. Those queries need a place that owns each crate's results.
- Fix, before HIR:
  - `Compiler` owns `CrateData { ast, def_map, attached, .. }` per crate.
  - One `compile_crate` runs every crate through the same steps, `std` included.
  - Callers read results through borrowed accessors.
  - The query slots of slice 1 then go on `CrateData`.

**AR4. There are two places faults are collected and three wrapper types.**
- The parser writes its faults into `ast::Crate.faults`. The driver then copies the new ones out by index
  (`compiler/src/lib.rs` `parse_crate`). Collect and resolve return their faults instead.
- The parser's fault kinds live in the `ast` crate (`ast/src/error.rs`), next to dead helpers and an I/O `PathError`.
- `CompileFault` wraps the faults of every stage. The tester's `MolFault` wraps them all again, and adds token faults.
- Showing a fault reads the file from disk inside `Display` (U2).
- Fix:
  - The parser returns a parser-owned `ParseFault`, like collect and resolve do.
  - `CompileFault` is the only wrapper, and the tester uses it.
  - Rendering takes the `SourceMap` from AR1, so it never touches the disk and works the same for the embedded `std`.

### Minor

**AR5. Lexer types leak into every stage.**
- `ast`, `collect` and `resolve` import `tokenizer::token::{Ident, Literal, InternalType, Symbol, TokenKind}`.
- A change to the token representation therefore ripples into name resolution.
- Fix: the AST owns its own vocabulary, such as `Name` and `Literal`. Alternatively, move the shared pieces (`Ident`,
  `InternalType`) into a small crate that the lexer also uses.

**AR6. The output of each stage is public and mutable.**
- The arenas of `ast::Crate`, the fields of `DefMap`, `Definition` and `Package`, `VecMap.vec`, and `ParsedCrate` are
  all `pub`.
- Any later stage can change an earlier stage's result, and no invariant guards it.
- Fix: as each stage settles, use `pub(crate)` fields with read accessors, and make the AST read-only after parsing.

**AR7. Dead layers are still around from earlier designs:**
- `utils::source` (filters on `.mol` files).
- `TokenStream` and `Snapshot` in the tokenizer.
- `ast::Package`, `Crate.root` and `Crate.packages`. These are unused now that collect owns the package tree.
- The `Try*` helpers in `ast/src/error.rs`.
- The legacy AST nodes (`Data{..}`, `union`, `this: bool`).
- The old `mol` name: `MolFault`, `MOL_PROJECT_PATH`, `mol_type.rs`.

They make the code base look bigger than it is, and they mislead agents into reusing them. Remove them before HIR
adds a layer of its own.

**AR8. The documents disagree with the code:**
- The pipeline plan says "the AST has no expression ids, so there is no side table" (Resolve and HIR, point 2). But
  `ast::Crate` has `ExpressionId`, `StatementId` and `BodyId` arenas, which is what side tables need.
  - The plan merges resolve and lowering into one pass because of that sentence, so the decision deserves a second
    look.
  - With side tables, resolve can stay a separate, testable stage that writes `ExpressionId → Res`.
- The collect crate docs say collect "keeps the impl blocks", but it does not (section 6).
- AGENTS.md says `cargo test` runs "every crate", but it runs none (section 0).

### Suggestions

**AR9. gol is inside the sol parser.**
- The parser has a `Language` flag, and gol forms are nodes of the shared AST.
- That is fine while gol only has to parse. But GOL.md says gol lowers onto sol.
- Decide before gol starts whether gol desugars into sol's AST, or into HIR, at one boundary. Otherwise every sol stage
  grows `if language == Gol` branches. Today there is one such check (`parser/src/ty.rs:172`).

**AR10. `utils` is a grab bag, and serde is everywhere.**
- `utils` holds collections, colours, fault rendering (with a `backtrace` dependency), ids, spans, printers and the dead
  `source` module. Every crate pulls all of it in.
- Almost every type derives `serde::Serialize`/`Deserialize`, yet outside tests I found no code that serializes
  anything. The serde bugs in U1 exist because nothing exercises that code.
- Consider dropping the derives until a cache needs them, and splitting fault rendering out of `utils`.

### What to do before slice 1

AR1 (a global `SourceMap`), AR3 (the driver owns per-crate data, and `std` follows the same path) and AR4 (one fault
channel) all reshape the interfaces that HIR will be written against. They are cheap now and expensive after slice 1.
AR2 can go in piece by piece, together with the bug it caused.

## 11. What is done well

- **Faults have names.** Tests in collect, resolve and the tokenizer assert the fault kind, never the message.
- **Ids are deterministic.** `DefMap` / `DefPath` sort files first and then use source order, and their disambiguators
  do not depend on file order.
- **`FileSystem` abstraction.** Disk, the embedded `std` and test crates share one walk, and one contract test runs
  against both implementations. Filesystem tests use temporary directories.
- **The parser is disciplined.** It has a classifier with no backtracking, one fault channel, progress and depth
  guards, and no `unwrap` outside tests.
- **The lexer is careful in most places.** It recovers from unterminated strings, dedups faults across rewinds, uses
  longest-match symbols, splits `>>` and tracks `nl_before` instead of `EndLine` tokens.

## 12. Suggested order of work

1. Make `cargo test --workspace` and clippy the real gate (section 0).
2. Fix T1, the lexer hang. It is one loop.
3. Before slice 1, fix AR1, AR3 and AR4 (section 10).
4. Fix C1, the package-level visibility. It changes what collect and resolve report everywhere.
5. Fix the parser grammar drift (P1 to P5), with a failing test first for each.
6. Fix the resolve re-export order and ambiguity (R1, R2), then memoise (R3).
7. Fix the printer parentheses (A1) and add round-trip tests.
8. Move the design questions (T3, P6, member duplicates, R4, aliases and the orphan rule) to `TODO.md`.

## 13. Answers to the implementation session's design questions

The implementation session put five questions under "Design questions found while implementing" in `TODO.md`. The
answers are now in `GRAMMAR.md` as O144 to O148.

| question | answer | GRAMMAR | work for the implementation |
|---|---|---|---|
| **T3:** should an unterminated `/* ..` comment be a fault? | Yes, `UnterminatedComment`, reported at the `/*`. Block comments nest, which is what the lexer already does. | 1 (`COMMENT`, and the text below it); O144 | Report the fault in `lexer/mod.rs` (around 320), and flip the test `unterminated_block_comment_ends_the_file` |
| **P6:** `**` and `&&` at the start of a line | The newline rule wins: a line that starts with `**` or `&&` continues the previous one. Inside a line, in prefix position, the parser splits them into two prefix operators, as it splits `>>`. A statement that starts with a double deref is written `*(*p) = 3`. | 1.2 rule 3; `unary` in 5; O145 | `continues_line` keeps treating them as binary. Keep the prefix split, and add an `err` test for `x := a\n**p = 3` |
| **`Wrapper(x) := w`:** a syntax rule or a checker fault? | A checker fault, `PositionalStructPattern`. The parser cannot tell `Wrapper(x)` from `Some(x)`. `Some(x) := opt` stays `RefutableBinding`, also in the checker. Struct patterns name their fields in every pattern position. | 4.1 (example), 5.17 (irrefutable bindings), 6 rule 5; O146 | The parser accepts these patterns. Resolve or typeck reports the fault once the name is known to be a struct |
| **Duplicate members** | `DuplicateItem` covers members, per owner: two fields, variants, trait items or methods with one name. That includes methods in different method blocks or files, and a variant and a method with the same name. A field and a method with the same name stay `FieldMethodClash`. | 2 ("Packages"); O147 | Check in collect when members are defined (`builder.rs` `define_member`), per owner and name |
| **Aliases and the orphan rule** | Look through plain aliases: an alias of a foreign type is that foreign type. A `distinct` type is local and may take any method. | 2.3 (after the orphan rule); O148 | `attach.rs:218`: resolve a plain alias before deciding whether the owner is local |

Two more notes for the implementation session:
- The finished design questions should be moved out of `TODO.md`, following the rule for finished items.
- Collect's own visibility bug (C1) is not a design question: GRAMMAR 2 already settles it.
