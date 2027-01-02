# AGENTS.md

Instructions for coding agents that implement the sol compiler in this repository. Read this first; it points to the long documents
instead of repeating them. Keep it short: whoever changes a rule here changes it in the same commit as the work.

## What this is

**sol** is a borrow-checked language (Rust's model, its own syntax). **gol** is its reference-counted sibling, designed but not built.
This repository is the sol compiler, written in Rust (edition 2024).

| path | holds |
|---|---|
| `crates/tokenizer` | the lexer and tokens |
| `crates/sol_common/vocab` | the words the lexer and the later stages share: `Ident`, `Literal`, `InternalType`, `DocKind`, and the `Target` compiled for and the C types it sizes (`CType`) (collect and resolve depend on this, not on the tokenizer) |
| `crates/sol_ast/ast` | the syntax tree |
| `crates/sol_ast/parser` | the parser; its tests are in `src/tests/` |
| `crates/sol_ast/collect` | the `DefMap`: every definition of a crate, by package and namespace |
| `crates/sol_ast/resolve` | imports, paths and attached members over `DefMap`s |
| `crates/sol_hir/hir` | the HIR model: names resolved, sugar taken out, bodies in arenas, and its printer `hir::visualize` |
| `crates/sol_hir/lowering` | the AST to HIR lowering (resolve and lowering in one pass, per body); the `Compiler` runs it for every crate, `std` included, and keeps the `Hir` in `CrateData` |
| `crates/sol_thir/thir` | the THIR model (interned types, item types, typed bodies) and its printer `thir::visualize` |
| `crates/sol_thir/typeck` | HIR to THIR; reads other crates' HIR on demand. So far item types, and in bodies literals, locals, operators, calls, `return`, struct literals, fields, methods, `if`, loops and `match` on literals, `&`, `&mut` and `*` of references, `extern "C"` signatures and their calls, lossless casts between numbers, `Ptr<T>`, the bytes of a `&str` and `len()` of a slice, and generic functions and structs, traits, impls, associated types, trait bounds on functions, trait objects, view types and the lifetime syntax of GRAMMAR 3.1 (without borrow checking), and closures (`Fn`, `FnMut`, `FnOnce`, `move`) with those bounds on functions, also with a function or a cast as the value, and generators of a `[dyn]T` or a `[]T`; the `Compiler` runs it for every crate, `std` included (where `NotYetSupported` is not shown), and keeps the `Thir` in `CrateData` (its tests are in `crates/compiler`) |
| `crates/sol_mir/mir` | the MIR model (bodies as basic blocks over places, types those of the THIR) and its printer `mir::visualize` (its tests are in `crates/compiler`) |
| `crates/sol_mir/builder` | THIR to MIR; so far function bodies with literals, locals, operators with their overflow and division checks, assignments, calls, control flow (`if`, loops, jumps, `&&`, `||`), `match` on literals, structs, fields, methods and defaults; the `Compiler` runs it for every crate and keeps the `Mir` in `CrateData` |
| `crates/sol_mir/borrowck` | ownership on the generic MIR; so far moves (`UseAfterMove`, `MoveOutOfBorrow`, `MoveOutOfDrop`), which drops run, with their flags, also on the way out of a panic, borrow conflicts (`BorrowConflict`, `MoveWhileBorrowed`) and lifetimes, by what typeck reads from each signature (`BorrowOutlivesValue`, `LifetimeMismatch`) (its tests are in `crates/compiler`) |
| `crates/sol_mir/mono` | monomorphization: from `main`, one concrete program with one type table for all crates, with a function `Drop<T>` for what each drop runs, which the layouts and the interpreter read and the tester prints to `visualize/mirMono.solc`; `InstantiationTooDeep` (its tests are in `crates/compiler`) |
| `crates/sol_mir/layout` | the size, alignment and field offsets of a type on a `Target`; so far no enums; the `Compiler` runs it for every crate, reports `InfiniteSize`, keeps the `CrateLayouts` in `CrateData`, and it prints them with `layout::visualize` (its tests are in `src/tests.rs`, those of structs, `distinct` types and the printout in `crates/compiler`) |
| `crates/sol_mir/interpreter` | runs the MIR on byte-addressed memory; so far numbers, `bool`, `char`, operators with their checks, jumps, calls (also into other crates and to host functions), structs, references and string literals, and writes to a sink through the host's `write`, and unwinds a panic; a finished run says what heap memory is left (its tests are in `crates/compiler`) |
| `crates/sol_mir/llvm` | the LLVM backend (inkwell, LLVM 23): an object file from the concrete MIR, linked with `cc`; so far what slice 5 in `docs/TODO-DONE.md` says, for 64-bit x86 (its tests are in `crates/compiler`, where with the feature every run test also runs the executable, with and without `Optimization::Full`) |
| `crates/compiler` | the `Compiler` driver (`compile_crate` runs parse, collect and the import and member checks for every crate, `std` included, and keeps each crate's results in `CrateData`; finds `.sol` and `.gol` files, `MixedPackage`), `CompileFault`, `FileSystem`, the prelude loader, what `explain` says about each fault (`explain.md`); snapshot tests |
| `crates/sol` | the command `sol` (PROJECT.md): `new`, `init`, `check`, `build`, `run`, `test`, `clean` and `explain`. It reads `Sol.toml`, which the compiler never does, and has the faults of it (`manifest.rs`); `build` needs its `llvm` feature. Its tests are in `crates/sol/tests/` and start the binary |
| `crates/sol_lsp` | the language server `sol-lsp`: the diagnostics of `sol check` in an editor, with what is not saved yet laid over the disk, the type of what is hovered over and go to definition, also into a copy of `std` that it writes to the cache; nothing else yet. How to set up an editor is in its `README.md`; its tests are in `tests/` |
| `crates/tester` | the default binary: runs the compiler over `testSolang/` and writes printouts to `testSolang/<package>/output/visualize/*.solc`, plus `output/faults.log` when there are faults, and otherwise runs `main`; with its `llvm` feature it also builds `output/<package>`, the executable, optimized as `-O2` does, and prints its LLVM code to `visualize/llvm.ll` and, optimized, `visualize/llvmOptimized.ll`, and its assembly to `visualize/asm.s` and `visualize/asmOptimized.s` |
| `crates/bench` | benchmarks of the compiler (docs/TODO.md, "Benchmarks"): `generate` writes the shapes of `corpus.rs` into `bench/generated/`, and `compile` times each stage over that corpus, `std` and two samples, with `--save` and `--compare` (in `target/bench/`). Times are compared on one machine; what does not depend on it, `compiler::Counts`, is held to limits by `crates/compiler/src/tests/counts.rs` |
| `crates/sol_common/utils` | collections, spans, ids, colours and the shared printer (`utils::visualize`) |
| `crates/sol_common/faults` | the fault machinery: `Faultable`, `FaultMode`, `DisplayErrorMode`, `Details` (labelled places, notes, fixes) and the renderer, `Backtrace` (the only crate with a `backtrace` dependency) |
| `bench/` | the corpus that only benchmarks read; `generated/`, which `crates/bench` writes, is not committed |
| `testSolang/` | sample sol crates (`sol` is the calc sample, `tally`; `compiler` is a scratch package agents may edit to try the compiler) and a gol one (`gol`): the finish line, not test fixtures to edit |

**The Rust compiler will freeze.** Once the checklist in `docs/TODO.md` ("After v0", "The freeze and the split") is built, this
compiler gets bug fixes only; a compiler written in sol takes over, and the documents, `std` and the samples move to its repository
(pipeline plan, "Backends, the toolchain and the bootstrap"). Until then, work toward that checklist comes first.

## Which document decides

1. **`docs/GRAMMAR.md`** decides the language: syntax, meaning and fault names (sections 1 to 9 are the core, frozen for v0; section 11 is accepted in part (O178): build what it does not mark [waits]; 10 and 12 are proposals put off until the compiler in sol runs, do not build them).
2. **`docs/compiler-pipeline-plan.md`** decides how the stages work and in which slice each piece is built.
3. **`docs/PRELUDE.md`** lists the prelude and the `std` packages.
4. **`docs/PROJECT.md`** decides `Sol.toml` and the command `sol`.
5. **`docs/TODO.md`** is what to build next.

**Do not edit `docs/GRAMMAR.md`, `docs/GOL.md`, `docs/PROJECT.md` or the proposals.** Language design happens in a separate session. When the grammar is unclear,
contradicts itself or seems wrong for the implementation, add the question to `docs/TODO.md` under "Design questions found while implementing",
build nothing on a guess, and carry on with something else.

## Commands

The dev shell (`nix develop`, or direnv with `.envrc`) provides cargo, clippy, rustfmt and LLVM 23. Only the LLVM backend needs
it: it is behind the `llvm` feature of `compiler` and of `tester`, and everything else builds without it.

```bash
cargo build
cargo test --workspace                         # every crate (plain `cargo test` runs only the tester, which has no tests)
cargo test --workspace --features compiler/llvm,sol/llvm  # also the backend and the tests that build executables (dev shell)
cargo test -p parser                         # one crate: parser, collect, resolve, compiler, tokenizer, utils
cargo run                                    # the tester over testSolang/; printouts in testSolang/<package>/output/
cargo run --features llvm                    # the same, and an executable of the package (dev shell)
cargo run -p sol -- explain UseAfterMove     # what a fault means, with a wrong and a right example
cargo run -p sol -- check --project testSolang/compiler   # the command `sol` on a project (PROJECT.md)
cargo install --path crates/sol --features llvm   # install `sol` (dev shell); without the feature it cannot `build`
cargo run --release -p bench -- compile --save before   # time each stage over bench/; after a change: --compare before
cargo clippy --workspace --all-targets
cargo fmt
UPDATE_SNAPSHOTS=1 cargo test -p compiler    # accept changed snapshots, then read their diff before committing
```

## How to work

- **Slice by slice** (`docs/TODO.md`, details in the pipeline plan). Add syntax to the parser only when a slice needs it, with the failing test first.
- **Test first, at every stage** (not only the parser): write the failing test, see it fail for the right reason (the fault kind it names, or the
  missing output), write the least code that passes, then tidy up with the tests green. Test and code go in the same commit.
- **Tests come from the grammar, not from the code.** Each `ok` line of `docs/GRAMMAR.md` is a positive test and each `err` line a test of the
  fault it names, so the tests check the language as specified, not what the implementation happens to do.
- **Never weaken a test to make it pass.** If a test looks wrong, stop and say so; if the grammar looks wrong, add it to "Design questions" in
  `docs/TODO.md`. Changing an expected fault kind, deleting a case or adding `#[ignore]` needs a sentence in the commit message saying why.
- **Snapshots are regression tests, not test-first.** For new behaviour write a small expectation by hand first (a few lines of printout, a
  fault kind); add or update the snapshot afterwards, and only after reading its diff. No coverage targets.
- **When an item is done, move it from `docs/TODO.md` to `docs/TODO-DONE.md`** (newest first, with the date and the commit). Do not tick it in place.
- **One stage per commit.** Messages start with the area, lower case, as in the recent history: `resolve: ..`, `collect: ..`, `parser: ..`, `compiler: ..`, `tester: ..`.
- Before a commit: `cargo test --workspace`, `cargo clippy --workspace --all-targets` and `cargo fmt` pass; after a change that the
  backend sees, also the first two with `--features compiler/llvm,sol/llvm`.
- Rust style: `docs/Guideline PROMPT CODE.md` (narrowest visibility, borrow over clone, small functions, early returns).

## Conventions in this codebase

- **Impls of the primitives in `std`** that are one block per type go in the package's `impls.sol` (`std.cmp`, `std.fmt`, `std.num`, `std.ops`); the traits and the rest stay in the file named after the package. Where a type has several, they are nested in one `Type::{ .. }` block (`u8::{ impl MaxValue { .. } }`), not repeated as `u8::impl ..`.
- **An item of `std` that the compiler needs** is marked `#[lang(kind)]` and listed in `crates/compiler/src/lang.rs`; nothing is found by its folder or name.
- **Faults have names**, the ones in docs/GRAMMAR.md (`DuplicateItem`, `ShadowedName`, ..). Each stage has its own fault type; the driver wraps them in `CompileFault`. A new name gets a section in `crates/compiler/src/explain.md`, whose examples a test compiles.
- **Tests name the fault kind, never the message.** Every checker gets positive and negative cases. A fault kind has a typed tag: `fault.kind.tag() == FaultTag::PositionalAfterNamed` (`FaultTag` is the parser's, in `parser::fault`; `TokenFaultTag`, `ParseTag`, generated next to the enum by `define_tagged_enum!`); parser tests use `assert_fault(src, FaultTag::..)` and `fails(src, FaultTag::..)`, never a `contains("..")` on a message.
- **Every stage has a printer** built on `utils::visualize` (`Writer`, the `Visualize` trait) that writes sol syntax; tests compare printouts.
- **Snapshots** live in `crates/compiler/src/tests/snapshots/`. Never accept a changed snapshot without reading the diff.
- **A `testSolang` package the parser cannot handle yet is hidden** by renaming it to `.name`, not deleted or rewritten.

## sol is not Rust

When writing `.sol` code (tests, samples, the prelude), do not write Rust. A Rust spelling is a hard fault in sol (GRAMMAR 7.1).

| Rust | sol |
|---|---|
| `fn add(a: i32, b: i32) -> i32 { a + b }` | `add(a int, b int) int => a + b` |
| `let x = 1;` / `let mut x = 1;` | `x := 1` / `mut x := 1` (no semicolons) |
| `snake_case` functions and locals | `camelCase`; types `PascalCase`, constants `UPPER_CASE` |
| `x as u8`, `String::from(s)` | `u8.(x)` (casts are `T.(x)`), `s.copy` |
| `Option<T>`, `Some(x)`, `None` | `?T`, `Some(x)`, `None` |
| `Vec<T>`, `&[T]` | `[dyn]T`, `[&]T` |
| `impl Trait for Point { .. }` | `Point::impl Trait { .. }` |
| `\|x\| x + 1` | `Fn{x => x + 1}` |
| `match` with `if let` | `match`, `is`, and variant blocks `.Some{ .. }` / `.Err{ .. }` (GRAMMAR 5.8) |
| `use a::X;` and `use b::Y;` on separate lines | one block, a path per line: `import (` `a.X` `b.Y` `)` (O169) |
| `self`, `Self`, `loop`, `while` | `this`, `This`, `for { }`, `for cond { }` |
| `#[derive(Clone, Copy)]` | `impl AutoClone {}` (`Clone` is implicit; Rust's `Copy` is sol's `AutoClone`) |

When unsure, find a construct in `testSolang/sol` or `docs/GRAMMAR.md` and copy its shape.
