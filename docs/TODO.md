# TODO

What is left to build and decide for sol (and later gol). When an item is done, **move it to [TODO-DONE.md](TODO-DONE.md)**
with the date and the commit; do not tick it here. The full plan for each slice is in `docs/compiler-pipeline-plan.md`
(gitignored, local only); the language is `GRAMMAR.md`, gol is `GOL.md`, the prelude `docs/PRELUDE.md`.

**The core (GRAMMAR sections 1 to 9) is frozen for v0.** Change it only when the implementation finds a real problem,
and record the change as the next O-decision (O143 onwards).

## Implementation: sol, slice by slice

Each slice ends with a running program and tests. The parser grows when a slice needs new syntax, failing tests first.

### Slice 0: collect and the front door
- [ ] **Parser catch-up with the grammar (O111 to O142).** The core of `testMol/sol` parses; its only parse fault left is the missing `}` at
  the end of `test_parser.sol` (a sample bug, see "Design questions"), and the rest of its output is resolve (`std.env`, imports of items that
  did not parse before). `tally` and `gol` still fail (`cargo run -- sol|tally|gol`). Done: `type .. limit`, view types and `&` declarations,
  enum payloads (with `#[from]` on an item), `?T` / `dyn` / `impl` / path types, `::impl` and `impl(A, B) {}`, variant and struct patterns,
  `is [not]`, variant chains, `.Variant(..)`, `name:` arguments, array and `<T>` casts, tuple `(a, b)` and named tuple `(id: 1)` literals,
  `Fn{..}` closures, `[for ..]` generators, `new` as an ordinary name. Also done for `tally` (`cargo run -- tally`: 0 faults): `mut` and attributes on parameters, `[..]T` slices, generics and supertraits on `trait`,
  slice patterns, and the proposal syntax of GRAMMAR 10 to 12, parse only (nothing checks it): `requires` / `requires.debug` / `ensures`,
  `invariant` / `invariant.test`, `law`, `holds`, `implies`, the overflow operators `+% +| +? /? %?` and their assignments. Binary precedence was
  renumbered by one to fit `implies` between `||` and ranges. `gol`: its 3 `.sol` files (`src/fast/`) now parse (a `?` that ends a line is the try operator, `Iterator<Item = T>` bindings); `gol` parses and resolves with 0 faults (`cargo run -- gol`): its `.gol` files are read (`shared struct`, `weak`, `Fn{weak w => ..}`, `sol { }`, `async`, `.await`, `task`/`spawn` blocks, `Fn(A) R` types, `This(a:, ..)`), and `std.env`, `std.fs`, `std.io`, `std.time`, `std.http`, `std.json` are stubs in `crates/compiler/standard`. Left: the `gol` forms (`sol { }`, `f"..."` strings, `&expr.method()[..]`), `move Fn{..}` and `async Fn{..}`. The old struct literal `Data{..}` and `union` still exist in the parser and AST: remove them once
  nothing uses them.
- [ ] The embedded prelude loader (virtual paths `<prelude>/io.sol`); in progress in the implementation session (`standard.rs`)
- [ ] `Target { pointer_width, endianness }`

### Slice 1: fizzbuzz
- [ ] The HIR model and its printer
- [ ] Resolve of bodies (locals, paths in expressions) on top of the import and member resolution that exists
- [ ] Typeck for non-generic code: builtin operators, literal defaults
- [ ] Lower to MIR, layout
- [ ] The interpreter with the `write` host function; prelude `println` and `printInt` in sol; builtin `Ptr<u8>`
- [ ] `extern "C"` blocks in the parser
- [ ] Tests: fizzbuzz output; rejected programs (unknown name, mismatched operands, wrong argument count) by fault kind

### Slice 2: traits and operators
- [ ] `impl` blocks, trait definitions with default bodies, generic parameters and bounds
- [ ] Trait resolution; operators through impls (the builtin path stays as the fast path)
- [ ] Associated types; generics with monomorphization

### Slice 3: ownership
- [ ] Moves, borrows and lifetimes on generic MIR: view types (O133, O138, O140), elision rule 4 (O135), reborrow coercion (O139)
- [ ] Drop elaboration, unwinding, `Drop`
- [ ] Tests: mostly rejected programs

### Slice 4: compile time
- [ ] `const if/for/match`, `X.type`, `#[implicit]` in the parser
- [ ] Const evaluation on the interpreter with fuel; reflection data; implicit traits; template checking

### Slice 5: LLVM
- [ ] Backend from concrete MIR and the shared layout
- [ ] Differential tests: every slice 1 to 4 program runs on the interpreter and as an executable with the same output

### Later
- [ ] Closures and captures, iterators
- [ ] Async: `task`, `spawn`, `spawn.parallel`, async closures
- [ ] Concurrency, FFI, `unsafe`
- [ ] Patterns (`is`, slice patterns), type aliases, limited types
- [ ] Rust-spelling faults and fixes (O142): the two tables, `sol fix`, `sol fix --suggested`, `sol check --json`
- [ ] `Sol.toml` driven multi-crate builds

## Finish line for v0

- [ ] `testMol/sol` (the calc sample) compiles and its tests pass
- [ ] `testMol/tally` compiles without sections 10 to 12 (or with them, if they are accepted by then)

## Parked, and until when

- [ ] **Contracts (GRAMMAR 10), capabilities (11), strictness levels (12):** decide after slice 3 runs; the borrow checker
  will change what is cheap to check. Prune them when deciding (the simplicity score).
- [ ] **gol (GOL.md):** start after slice 3 runs; gol lowers onto sol, so the borrow checker's lessons change its lowering first.
- [ ] **gol: generics across the boundary** (GOL.md 11): whether a generic gol function can be called from sol, and how a sol
  generic instantiated with a `shared` type is laid out. Decide when gol starts.
- [ ] **gol: the collector, `Sync<T>` locking, `gol explain`** (GOL.md 11): when gol starts.
- [ ] **The agent reference page** (GRAMMAR 9, open list): once `testMol` compiles and passes.
- [ ] **std packages beyond the prelude** (docs/PRELUDE.md 8): drafted when a sample needs them.

## Design questions found while implementing

Add them here as they come up; each one leaves as an O-decision in GRAMMAR.md (and moves to TODO-DONE.md).

- `testMol/sol/src/parser/test_parser.sol` ends inside `lexFaultsPassThrough() { assert(..)`: the closing `}` is missing, so the file is a parse fault. Sample files are not edited here; the owner of `testMol` fixes it.
- GRAMMAR 5.10 lists `err Fn{a b => a}` (missing comma), but `closure_param = pattern [ type ]` makes `a b` a parameter `a` of type `b`, which is legal. The parser takes the typed reading; the `err` example needs another rule (or removal).
- `testMol/gol/src/api/routes.gol` writes `import ( .. json )`, a bare external crate name. GRAMMAR's `import_path = root ( segment_chain | '.' group )` needs a segment after the root, so the parser reports `invalid import path`. Is `import json` (the crate itself) allowed?
- `testMol/gol/src/api/routes.gol:30-34`: `Response.json(\n 200,\n json.toString(..).Err{ .. }\n ),` has a newline before `)` without a trailing `,` (the list rule, GRAMMAR 1.2). A sample bug unless the rule has an exception for a last argument that ends in `}`.
- `Fn{weak w, item => ..}` (GOL.md 4): the parser reads `weak` before every captured name (`Fn{weak a, weak b, x => ..}`), because `item` after the comma is a parameter. GOL.md should say whether one `weak` covers a list.
- `PositionalStructPattern` (O146): the checker reports a positional field on a struct pattern (`Wrapper(x) := w`) and `RefutableBinding` for a variant in a `:=`. The parser accepts both already; build it with name resolution of bodies. (review P5)
- `1_` (a trailing `_` on a number) lexes as the number `1` and the name `_`. Is it a fault (`BadNumberSeparator`), or are `1_` and `1_u8` legal? (review T Minor)
- A folder `src/tests` and the folder `tests/` next to `src/` both become the package `[tests]` (collect `package_names`), so a lookup returns whichever package came first. Is `src/tests` legal, or is a `tests` child of the root a `DuplicatePackage` fault? (review, collect Minor)
- The pipeline plan (Resolve and HIR, point 2) says "the AST has no expression ids, so there is no side table", and merges resolve and lowering into one pass because of it. But `ast::Crate` has `ExpressionId`, `StatementId` and `BodyId` arenas, which side tables need. Keep the merge, or keep resolve a separate stage that writes `ExpressionId -> Res`? (review AR8)
- gol is inside the sol parser (a `Language` flag, gol nodes in the shared AST). Does gol desugar into sol's AST, or into HIR, at one boundary? Decide before gol is built, or every stage grows `if language == Gol`. (review AR9)
