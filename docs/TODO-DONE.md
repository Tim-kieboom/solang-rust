# Done

Items move here from [TODO.md](TODO.md) when they are finished: newest first, with the date and the commit.

## Implementation

### `pub mut` fields
- 2027-01-02 O189: `mut` alone makes a field assignable wherever it is readable, so another crate may assign and
  update a `pub mut` field; `mut(crate)` also makes it readable in the crate; `RedundantVisibility` warns of
  `pub(crate) mut(crate)` and of `mut` without `pub`, with a safe fix. `ExpectedWriteVisibility` is gone. This commit.

### A `&mut` to owned text refers to the owner
- 2027-01-02 O188, the first part: `&mut str` is one pointer to the owned `str`, so `*name = ..`, `replace`, a generic
  `*slot = value` and `list[0] = ..` on a `[dyn]str` replace it, and it coerces to `&str`. This commit.

### A value is moved out of a box
- 2027-01-02 `*p` on a `*T` is a place: what it holds is moved out, copied or given anew, the parts left in it are dropped with the box, and its memory is freed. The test that expected `MoveOutOfBorrow` for `take(p.socket)` through a box now expects the move. This commit.

### A number read through a view is no borrow
- 2027-01-02 A field of plain data copied out of a view type no longer counts as borrowing what the view does, so a method of a `Parser&` can return an error with a `&'static str` and a position (was `LifetimeMismatch`). This commit.

### `sol test` says what is wrong in `std`
- 2027-01-02 A test that ends at something `std` could not give code for shows the fault of `std` above the error. This commit.

### A variant on a line of its own says it continues the line above
- 2027-01-02 `UnknownItem` of a variant written `.Name` at the start of a line has a note saying that the line continues
  the one above, with `return` and the enum's name as the ways out. This commit.

### A failed build says what is wrong in `std`
- 2027-01-01 When `sol build` or `sol run` cannot build or run a program, it checks `std` on its own and shows its move
  and borrow faults, and what is not built yet in a function the program calls. This commit.

### `todo()` says what it is
- 2027-01-01 Without a message of its own, `todo()` panics with `not yet implemented`, not an empty line. This commit.

### `E.VARIANTS`
- 2027-01-01 Every variant of an enum without payloads, as a `&'static [..]E` in static memory, in both backends (O172).
  A test that expected `NotYetSupported` is replaced. This commit.

### `str.fromUtf8`
- 2027-01-01 `str.fromUtf8(bytes [&]u8) ?&str` of PRELUDE 4 is public: it checks the bytes and borrows them. This commit.

### `==` and `!=` of slices
- 2027-01-01 Two slices are equal when their lengths and items are, by an impl of `PartialEq` on `[..]T` in `std`.
  This commit.

### `[]T` is used as the slice of its elements
- 2027-01-01 `len()`, indexing, ranges, loops behind a `&`, and the methods and `Len` of `[..]T`; `Debug` is an impl on
  `[]T`. A loop over a `[]T` by value is still left. `FixedArray` of `std` is `BoxedArray`. This commit.

### A dereference of a slice
- 2027-01-01 `(*s)[i]`, `(*s)[a..b]` and `(**r)[i]` are what `s` refers to (`NotYetSupported` before). This was what
  TODO.md listed as left of slice 5; no other program was found that reaches the backend's refusals of a dereference of
  a slice and of a reference to one, which stay as guards. This commit.

### The seed of `Map` and `Set`
- 2027-01-01 `SOL_HASH_SEED` fixes the hashes of `Map` and `Set`; without it each run draws a seed. A `Hasher` that
  the program makes is not seeded. Both in the interpreter and the LLVM backend. This commit.

### `#[real(..)]` and `NoTestBackend`
- 2027-01-01 A test takes a `Process` and gets the real backends it asks for (`fs`, `env`, `process`); without
  `#[real(process)]` one that takes a `Process`, or reads the one of its `System`, is `NoTestBackend`. This commit.

### `Env.var` and `Process.run`
- 2027-01-01 `System` has `fs`, `env` and `process`. `Env.var(name)` reads the environment variables, none in a test;
  `Process.run(&command)` starts a program and gives its exit status, output and error stream, and panics in a test.
  Both in the interpreter and the LLVM backend. This commit.

### `for` over a `Map` and a `SortedMap`
- 2027-01-01 By value and behind a `&`, one name binds the pair and two bind the key and the value. This commit.

### `for .. in` over `IntoIterator`
- 2027-01-01 A value with an impl of `IntoIterator` is looped over, which takes it; `Set` and `SortedSet` have one, and
  behind a `&` are looped over as their `iter()`. This commit.

### `impl Bound` as a return type
- 2027-01-01 The body decides one type, which has the bounds (`BoundNotMet`, also a closure that cannot be called as
  often as `impl Fn` says); a caller has only the bounds, and monomorphization puts the type in. This commit.

### Closures that store into a capture
- 2027-01-01 Where a closure is made, what its body puts into one capture borrows what the others do, and a direct
  call adds what its arguments borrow. This commit.

### `Deref`, `DerefMut` and `std.cell.RefCell`
- 2027-01-01 `*x`, and fields and methods a type has not itself, go through `Deref`, and through `DerefMut` where
  what is reached is changed. `RefCell.(v)` lends by `borrow` and `borrowMut`, which panic when the value is lent the
  other way; `replace` and `intoInner`. This commit.

### `std.cell.Cell`
- 2027-01-01 `Cell.(v)`, `get`, `set`, `replace` and `intoInner`, named as Rust names them. A `&` that reaches a `Cell`
  borrows as a `&mut` does for what is written through it, and LLVM is told nothing about it. This commit.

### `SortedMap` and `SortedSet`
- 2027-01-01 Both are B-trees in key order (PRELUDE 2), in the prelude, with the methods of `Map` and `Set`. `str` is
  `PartialOrd` and `Ord`, by its bytes. This commit.

### `Set<T>`
- 2027-01-01 `std.collections.Set`: `insert`, `remove`, `contains`, `len`, `isEmpty`, `iter`, `clear`, `==`, `.copy` and
  `Debug`, named as Rust names them (PRELUDE 4). `none` is `Clone`, as it is `AutoClone`. This commit.

### More methods of `Map` and `[dyn]T`
- 2027-01-01 `Map` has `iter`, `keys`, `values` and `clear`; `[dyn]T` has `remove`, `removeFirst`, `clear` and
  `reserve`. This commit.

### A closure's own parameters, and `this`
- 2027-01-01 A parameter that nothing asks a type of is what the body makes of it (`x := Fn{it + 1}`, GRAMMAR 5.10),
  and a closure in a method captures `this` as it does a local. This commit.

### `return` inside a closure
- 2027-01-01 `return` leaves the closure (GRAMMAR 5.10), also where nothing says what the closure gives: its body and its
  `return`s then agree on it. This commit.

### `#[if(test)]` and `#[repr("u16")]` are no longer passed over
- 2027-01-01 `#[if(test)]` on an item, a method or an import, and `#![if(test)]` on a file, leave it out of a build that
  is not for tests; any other condition is `NotYetSupported`. `#[repr("u8")]` to `#[repr("u64")]` give the tag of an enum
  that size, in the interpreter and the backend; another `repr` is `NotYetSupported`. This commit.

### `displayStr` and `readToStr`
- 2027-01-01 O185, what was built under the old names: `Display.toString` is `displayStr` and `Fs.readToString` is
  `readToStr`, in `std`, the tests and the samples. This commit.

### `AutoClone`, with `Clone` as its supertrait
- 2027-01-01 O184: `AutoCopy` and `DropAutoCopy` are `AutoClone` and `DropAutoClone` in `std`, the compiler, the tests and
  the samples. A type that is not `Clone` cannot be `AutoClone` (`BoundNotMet`); `Ptr<T>` and `PtrMut<T>` say they are
  `Clone`, whatever `T` is. A supertrait of an impl is now checked with the `where` bounds of that impl. This commit.

### `TODO.md` checked against the compiler
- 2027-01-01 The entries of slices 1 to 4 and of the closures were cut down to what is still missing. Found built and no
  longer listed: blanket impls, generic traits, supertraits and associated types, `UntypedEmptyArray`, `toString`,
  f-strings and `StringBuilder`, `Display` and `Debug` of `char`, the floats and `str`, float to integer casts, a struct
  with a `const N` parameter, patterns as closure parameters, names bound in an or-pattern, an enum as a `const`, and
  O176 (a line that starts with `<`). This commit.

### The samples' tests run as executables too
- 2027-01-01 With the `llvm` feature, a test of the compiler builds every `#[test]` of the calc sample and `tally` into
  an executable, unoptimized and optimized, and runs it: all 50 pass. An `Fs` reaches real files there, in a folder
  of its own. `sol test` still runs them in the interpreter only. This commit.

### The finish line: `tally` builds and its tests pass
- 2027-01-01 `testSolang/tally` has no fault and its 28 tests pass in the interpreter. The last of it: `[dyn]T` has
  `insert`, `drain(..)` and a copy of a slice (`[dyn]T.(slice)`), a bare `..` is a value, `StringBuilder` has `build`,
  byte strings are typed and run, `const` code may borrow a `[dyn]T` as a slice, and the built-in cast to the base of a
  `distinct` type comes before a written cast of that base. In the sample, `Entry.lines` became `pub const`. This commit.

### `for` loops in `const` code
- 2027-01-01 The iterators that a `for` loop makes of a range, a slice and an array, by reference, and the indexing and
  slicing of a slice are `const` in `std`, so a `const` function may do these. A loop over an iterator of one's own that is not `const` is still rejected.
  This commit.

### Integers: overflow methods and `toLeBytes`
- 2027-01-01 `std.num` has `Overflowing<T>` and the traits `OverflowingAdd`, `OverflowingSub` and `OverflowingMul`, in the
  prelude, for every integer but `u128` and `i128`: `checked`, `wrapping` and `saturating` are their default methods until
  provided impls (O171) are built. The integers of a fixed width have `toLeBytes`. All are `const`. This commit.

### LLVM backend: constants and structs are written where they go
- 2027-01-01 A constant operand was stored into a temporary of its own and then copied, and every struct, variant,
  tuple and array was built in a temporary (`made`) and then copied whole. A constant is now written straight into
  its place (`Writer::write`), and a value made of parts is built in place unless a part may read the memory it
  replaces (`Writer::apart`): a part of the same local, or one read through a pointer where the written local is
  borrowed, is the result or a parameter. The LLVM code of the many-impls shape at 4n is 7% shorter (30 546 to
  28 446 lines); `sol build --release` of it 330 ms to 315 ms, of many drops 471 ms to 427 ms. Most of what `-O2`
  is given is still the memory of each local: the next step would be to keep locals that are never borrowed out of
  memory. This commit.

### `Hash`, and `Map` as a hash map
- 2027-01-01 `Hash` has `hash(&this, hasher &mut Hasher)`: written in `std` for the primitives, `str` and `[dyn]T`, and
  generated for structs, enums, tuples and `distinct` types. `Map` finds its keys by their hash (`K: Hash + Eq`), and two
  maps with the same entries are equal in any order. This commit.

### Build time: the runtime in C is compiled once, and the tester optimizes each module once
- 2027-01-01 Every link handed `cc` the source of the runtime in C (`files.c`), so each executable compiled it
  again (38 of the 56 ms of a link). `build.rs` of `compiler` now compiles it once with the `llvm` feature, with `cc`
  or what `CC` names, and the link is given its object; a test with a stand-in linker holds that no `.c` file reaches
  it. The tester built and optimized the module of a program once for each of `llvm.ll`, `llvmOptimized.ll`, `asm.s`
  and `asmOptimized.s`; `llvm::texts` (`Compiler::llvm_texts`) gives the code and the assembly of one module, and a
  test holds them equal to those of each alone. `sol build` of `testSolang/compiler` 212 ms to 195 ms, a run of the
  tester 1.37 s to 1.07 s. What is left of its 440 ms of LLVM and linking is mostly `-O2` over a module of 50 000
  lines. This commit.

### `for key, value in &map`
- 2027-01-01 A `for` loop with two names over a `&Map` gives each key with its value. This commit.

### `Map.getMut` and `Map.remove`
- 2027-01-01 `getMut` gives the value of a key to change where it is kept, and `remove` takes a key out and gives its
  value. This commit.

### Compile time: `std` is not checked for moves and borrows again
- 2027-01-01 Every compile checked the moves and borrows of `std` again, though nothing a crate does changes them.
  Loading `std` now only writes out its drops; `Compiler::with_standard_checked` checks it all, and
  `the_embedded_source_of_std_is_free_of_faults` does so, holding `std` free of such faults. A test holds that a
  compile leaves them out otherwise. Against the run before: the borrow check of `std` 16.6 ms to 4.7 ms, its total
  35.7 ms to 26.2 ms (42.0 ms before the shared walk). This commit.

### Compile time: the move check and drop elaboration share one walk
- 2027-01-01 The move check walked each body to its fixed point, and drop elaboration walked it again for the
  same states. `moves::check` now also gives what becomes of each drop (`drops::decide` over the states it found),
  and `borrowck::elaborate_checked` applies that without a second walk; `elaborate_drops` stays for MIR that was not
  checked. The move walk and the borrow check each work out the reverse postorder of a body once. Against the run
  before: the borrow check of `std` 22.0 ms to 16.6 ms, its total 42.0 ms to 35.7 ms, and about -20% of the borrow
  check for every shape. This commit.

### Compile time: the move analysis forgets a moved local that nothing names again
- 2027-01-01 A local that was moved stayed in the states of the move walk until its storage ended, so a body that
  moves many values early, as a chain of structs each moved into the next, carried all of them into every later
  block. Where a local holds nothing on every way and no block that can still be reached names it, the walk now
  leaves it out: that it was moved tells only a later read or write, and what a drop or the end of its storage does
  is the same for one that was never written. Where a block can still be reached is told by reverse postorder: the
  last place of a block that names each local, and the first place that each block can reach (`Mentions` in
  `borrowck/src/moves.rs`). A test holds what is carried linear for a chain of drops. Against the run before: the
  borrow check of many drops at 4n 18.8 ms to 7.4 ms, its total 22.8 ms to 11.0 ms. This commit.

### Compile time: monomorphization works out the drop of each type once (N4)
- 2027-01-01 Whether a type needs a drop asked it again of each part, with nothing kept, and `drop_method` looked at
  every impl of every crate each time it was asked, so the drops of a chain of structs were quadratic. The builder of
  `mono` now keeps, by type, what `needs_drop` answered (`true`, and `false` where its walk met no type again) and
  which `drop` `drop_method` found; asking again with another instance changes nothing, since each shape is wanted
  once. `Program::drop_lookups` and `Counts::drop_lookups` count the types worked out and the impls looked at; a test
  holds them linear for a chain of drops. Against the run before: monomorphize of many drops at 4n -95% (26.3 ms to
  1.2 ms), its total -51%. This commit.

### Compile time: the dataflows of borrowck walk blocks in reverse postorder (B6)
- 2027-01-01 The move walk took the block with the lowest number next, the borrow walk the last one found, and
  liveness went round all blocks by their numbers, so a body whose cleanup blocks come late was walked about eleven
  times over. `mir::Body` now gives `successors` and `reverse_postorder`; the move walk and the borrow walk take the
  block that comes first in reverse postorder, and liveness goes round in postorder, so that a body without a loop is
  walked once (liveness twice, the second to see that nothing changed). `live_before` builds its list from the end
  and turns it around, instead of putting each entry in front. `Counts::moves_walked` counts the blocks the move
  walk walked; two tests hold it and the borrow walk's visits linear for a chain of drops. Against the run before:
  the borrow check of `testSolang/compiler` 108 ms to 10 ms (-91%, its total 115 ms to 16 ms), of many drops at 4n
  -93%. This commit.

### Compile time: `satisfies` and `needs_drop` keep their answers (N4)
- 2027-01-01 Whether a type has a trait, and whether it needs a drop, was worked out again at each question, and
  a struct asks both of each of its fields, so a chain of structs or a deeply nested generic type was quadratic. The
  checker now keeps the answers for a type that is settled: one that names no type parameter, associated type or
  closure (`Checker::is_settled`). `satisfies` keeps only what it found outside any assumption of `all_have`, and
  `needs_drop` keeps `true`, and `false` where the walk met no type again. Two tests hold the impls visited linear
  for a chain of drops and for one deeply nested value. Against the first bench run, type check at 4n: many drops
  -100%, deep generic nesting -99%. This commit.

### Compile time: trait queries look only at the impls that could answer them (Y6)
- 2027-01-01 Every trait query of typeck collected every impl of every crate, sorted them, and lowered the type of
  each again. The impls are now gathered once per checker, from the HIR alone (`ImplIndex` in
  `typeck/src/traits.rs`): in definition order, by each trait they name, and by each method name of those traits.
  `satisfies`, `satisfies_with`, `has_written_impl`, `impl_method`, the normalizing of associated types, the check of
  overlapping impls and `writes_debug` look at the impls of their trait, `trait_methods` at those with a method of
  its name, and the type an impl is for is lowered once (its scope is the impl's own). A test holds the impls visited
  linear for many traits of one impl each. Against the first bench run: type check of `std` -90%, of
  `testSolang/compiler` -90%, many impls at 4n -93%, deep generic nesting and many drops at 4n -97%. This commit.

### Compile time: the move analysis keeps only the locals in use
- 2027-01-01 The states of the move analysis (`borrowck/src/moves.rs`), which the check of moves and the elaboration of
  drops walk, held every local of a body: each local that was not written yet was in `empty` and `gone`, and each
  block cloned all of it, so a long body cost its blocks times its locals. A state now holds by local only those that
  differ from one that holds nothing and was not moved, as before it is written and after its storage ends; every
  operation on paths stays within one local, so what it finds is the same. The parts of a local are shared between
  states (`Rc`) and copied where one changes, and a join skips parts that are shared. `Counts::moves_carried` counts
  the locals and paths carried into blocks; a test holds it linear for a body of short-lived temporaries. Against the
  first bench run: the borrow check of `testSolang/compiler` -74% (total -69%), many small functions at 4n -94%, one
  long body at 4n -78%, many drops at 4n -46%. This commit.

### Benchmarks of the compiler: a harness
- 2026-12-31 Step 3 of "Benchmarks": `cargo run --release -p bench -- compile` compiles `std`, `testSolang/sol`,
  `testSolang/compiler` and each generated shape a few rounds (`--rounds`, 5), each entry in a process of its own, and
  prints tables of the median and the fastest of each stage of `compiler::Timings` (a package without what `std` took),
  the peak memory from `getrusage`, and for each shape the time at 4n over that at n with the stage that grew the most.
  `--save name` writes `target/bench/name.json`, `--compare name` prints the change of each stage against it, `--only`
  picks entries. No dependency: the JSON and `getrusage` are written out. The first run put the total at 4n over n at 11
  for small functions, 9 for one long body and for `const for`, 6 for impls, 3 for templates, 10 for generic depth (all
  in type check) and 25 for drops; the borrow check alone grew 13 to 49 times wherever it had work (B6). This commit.

### Benchmarks of the compiler: a corpus
- 2026-12-31 Step 2 of "Benchmarks": `cargo run --release -p bench -- generate` writes the generated shapes into
  `bench/generated/` (ignored by git), each at n, 2n and 4n: many small functions, one long body (B6), many impls of one
  trait (Y6), nested `const for` (Y6), templates that call each other (N3), deep nesting of generic types, and many
  types that need drops (N4). The shapes are in `crates/bench/src/corpus.rs`, whose tests compile each without faults;
  `std`, `testSolang/sol` and `testSolang/compiler` are read where they are. This commit.

### Benchmarks of the compiler: counters, as tests
- 2026-12-31 Step 1 of "Benchmarks": `Compiler::counts()` gives `Counts`, numbers that do not depend on the machine, each
  counted by the stage that owns it: how many times each crate's MIR was built and the rounds of templates (slice 4),
  the instances `mono` made (`Program::instantiated`), the impls typeck's trait queries looked at (`Typed`), the
  statements the borrowck dataflow looked at (`Borrows`) and the blocks a run took (`Finished::steps`).
  `crates/compiler/src/tests/counts.rs` holds each to a limit: a chain of templates takes one round per link (N3), the
  others grow at most about 4 times from n to 4n. This commit.

### `main(sys System)` and real files
- 2026-12-31 `pub main(sys System)` is handed the `System` (`std.system`, in the prelude), whose `fs` reads and writes the
  files of the operating system: the interpreter does it itself, and a built program is linked with `files.c` of the
  backend. A test is handed the backends of a test instead. This commit.

### The first capability: `Fs` in tests
- 2026-12-31 `std.fs.Fs` is a capability (`#[capability(fs)]`, `CapabilityAttribute` outside `std`), with `readToString`
  and `write` on files in memory that the interpreter keeps; a `#[test]` that takes an `Fs` is handed one of its own by
  `sol test`, and `IoError` is `Display`. Tally went from 34 faults to 23. This commit.

### `.copy` of what owns something, and the order of `distinct` types and structs
- 2026-12-31 `.copy` of a `Clone` struct, tuple, enum, `[dyn]T`, `distinct` type or `str` gives a value of its own:
  `copyValue` of `std.marker`, whose body monomorphization writes for each type. A `distinct` type has the implicit
  `PartialEq`, `Eq`, `PartialOrd` and `Ord` of what it is made of, an empty `impl PartialOrd {}` of a struct compares its
  fields in turn, and `[dyn]T` is `Eq`. Tally went from 52 faults to 34. This commit.

### The calc sample passes its tests
- 2026-12-31 The first item of the finish line for v0: `testSolang/sol` compiles and its tests pass, run by `sol test`, which
  runs every `#[test]` in the interpreter. For it, `PartialEq` takes its other side as a type argument, `str` compares with a
  `&str`, `assert`, `assertEq` and `assertNe` have bodies, the default of a type parameter fills a type that is decided in
  part, and `?T` has the `PartialEq` that is implicit, which compares what a `&T` in it refers to. This commit.

### The arguments are an iterator
- 2026-12-31 `std.env.args()` gives an `Args`, an `Iterator<Item = str>`, where it gave a `[dyn]str`, and `Iterator` has
  `skip(count)`, `toDynArray()` and `toArray()`. The calc sample takes its arguments with `toDynArray()`. This commit.

### `new` and the arguments of a program
- 2026-12-31 `new(v)` of `std.mem` puts a value on the heap, and dropping a `*T` drops what it holds and frees it
  (GRAMMAR 5.32). `std.env.args()` gives the arguments, the program's name first, and panics on one that is not UTF-8.
  The calc sample runs. This commit.

### What the calc sample stopped at
- 2026-12-31 `?` puts an exit's payload through the cast of the returned variant, a written one or that of `#[from]`
  (GRAMMAR 5.15). `limit` types, made by `tryFrom` alone and left by the base cast (2.10). Format specs with fill,
  alignment, sign, zeros, width and precision, both of which may be `{expr}`; `FormatSpec`, `Align`, `f.spec()`, `f.pad` and
  `f.padNumber`; a float with a precision is rounded half to even. The borrows of a `This` with several lifetimes are told
  apart. An associated function of an enum is no variant. The LLVM backend raises floats to a power and calls a function
  that never returns where another type is wanted. This commit.

### `for i, x in ..`
- 2026-12-30 A loop over items with an index runs, over `Iterator.enumerate`: `Enumerate<I>` of `std.iter` gives each item
  with its place, counted from zero. This commit.

### The `sol` command, steps 2 to 8
- 2026-12-30 The crate `crates/sol`: `new`, `init`, `check`, `build`, `run` (also `--interpret`), `clean` and `explain`,
  which moved out of the tester, and `Sol.toml` with its faults. A `kind` or `version` of the wrong shape is
  `InvalidManifest`. The faults of a `.sol` file show its absolute path. This commit.

### The `sol` command, step 1: linking is in `compiler`
- 2026-12-30 `Compiler::build_executable` writes the object file and links it with `cc`, or what `CC` names, at the
  optimization asked for; an error names the file or the linker. The tester calls it. This commit.

### Borrows of what a `*T` points at
- 2026-12-30 What a `*T` points at is its own (`Projection::Owned` in the MIR), so nothing borrowed from a local box
  outlives it; it was taken for data behind a reference. This commit.

### Fields and methods through `*T`
- 2026-12-30 A field and a method are reached through an owned pointer, which is as mutable as what it is reached through.
  Reading through it is no bit copy as through a `Ptr`: nothing is moved out of it, and writing drops the old value. This
  commit.

### Patterns through a reference that is held
- 2026-12-29 A literal, range, variant or tuple pattern looks through a field or part that is a reference, so `.Ident("x")`
  matches a `&str` payload; names below it bind references. This commit.

### Head lifetimes in a trailing block
- 2026-12-29 The lifetimes a `struct` or `enum` declares are known in its trailing block and the impls in it, in the
  signature checks and in what the borrow checker reads off a signature. This commit.

### `&T` children in implicit `PartialEq`
- 2026-12-29 A type that holds a `&T` (also a `&str`) is `PartialEq` when `T` is, as `Token&` of the calc sample needs.
  This commit.

### Tuples
- 2026-12-29 Tuple literals, `.0`, `(a, b) :=`, tuple patterns in `match`, and `PartialEq`, `Eq`, `Debug` and `Clone` of a
  tuple whose parts have them. This commit.

### `[N]T` of any length
- 2026-12-29 `<const N uint>` on impls and functions, generics in front of a type head (`<T, const N uint> [N]T::impl`), and
  `Debug` of `[N]T`. This commit.

### What `eval.sol` of the calc sample needed
- 2026-12-29 The reborrow coercion of `&&T` and `&*T` (5.15); `.copy` of an `AutoCopy` value and of a text; a variant written
  without its `()` payload when the payload is a type parameter; `const` in a method block, and `f64.PI`. This commit.

### `::where` and `Map`
- 2026-12-29 `Type<T>::where T: Bound { .. }` bounds what the head declares for every method and impl of the block; `Map` has
  `insert`, `get`, `contains` and `len`. This commit.

### `std` methods the calc sample reaches for
- 2026-12-29 `char.isDigit`, `isAlpha`, `lenUtf8`, `Display` and `Debug`; `?T.take` and `okOr`; `replace`; `str.chars`, `find`,
  `rfind`, `startsWith`, `endsWith`, `repeat`; `[dyn]T.get` and `iter`; `f64.sqrt`; `T.parse` of the integers and `f64` with
  `ParseError`. This commit.

### `[N]T` and `[a, b]`
- 2026-12-29 An array literal is a `[N]T`: indexed, sliced, measured, looped over by reference and passed as `[&]T`, all as the
  slice of it, and its elements drop with it (`dropSlice` in `std`). `UntypedEmptyArray`. This commit.

### `[dyn]T.[a, b]`
- 2026-12-29 An array cast of a growable array makes it and pushes the items from the left. This commit.

### Range slicing
- 2026-12-29 `&a[x..y]`, `x..=y`, `x..`, `..y` and `..` take a part of a `[dyn]T`, a slice or a `&str`, changeable through `&mut`
  (not of a `str`); a bound past the end, or a cut inside a char, panics. This commit.

### Slices `[&]T` and `[&mut]T`
- 2026-12-29 `&xs` of a `[dyn]T` is a slice where one is wanted (5.15), `s[i]` reads and changes its elements, and `for x in s` loops
  over it; a borrowed array is looped over as its slice. This commit.

### `for .. in` over `[dyn]T`
- 2026-12-29 `for x in &xs` gives `&T`, `for x in &mut xs` gives `&mut T`, and `for x in xs` takes the elements; the iterators are in
  `std.collections`. A borrow stored in a loop was forgotten after it, which is fixed in the borrow checker. This commit.

### `for .. in` over ranges and iterators
- 2026-12-29 `a..b` and `a..=b` are `Range<T>` and `RangeInclusive<T>` of `std.iter`, iterators for every integer; `for x in it` takes any
  `Iterator`, also a type of the user's and a `&mut` one. Without `IntoIterator` yet, see TODO.md. 96b8df1. The body of the loop
  decides which integer a range counts (this commit).

### `Sink.writeChar`
- 2026-12-29 A provided method that goes through `write` (O174); one UTF-8 encoder in `std.str`, `Utf8`, for it, the console and
  `StringBuilder.push`, so the console no longer writes one byte for each character. This commit.

### Casts of `char`
- 2026-12-29 `T.(c)` into every integer that holds `0x10FFFF`, `char.(byte)`, `char.tryFrom` of every integer, `T.tryFrom` and `T.lossy`
  of a `char`, and `LossyCast` for the rest (O173). This commit.

### Generated `PartialEq` and `Debug` of enums
- 2026-12-28 Written in MIR by monomorphization, since reflection does not reach a payload; `&T` no longer has `PartialEq`
  (O163). This commit.

### Comparing and debugging text, arrays and options
- 2026-12-28 `PartialEq` and `Debug` of `str`, `[dyn]T` and `?T`, and `Debug` of a `&T` whose `T` has it; `where` of an impl bounds
  a parameter of the head; a `distinct` parameter of a view method borrows nothing of the view. This commit.

### Enums with a table of values
- 2026-12-28 What the values give: `T.(e)`, `E.tryFrom(x)` (`TryFromPayloadEnum`) and `Display` of an `as &str` enum, this commit.
- 2026-12-28 An enum `as &str`, `char` or `bool` is made and matched; `MissingEnumValue`, `DuplicateEnumValue`. What is left is
  in TODO.md.

### Conversions between numbers
- 2026-12-28 `T.lossy(x)` with floats and C types, and `T.tryFrom(x) ?T` between numbers, `Some` only for an exact value.

### Lang items
- 2026-12-28 `std` marks what the compiler needs with `#[lang(..)]`, so none of it is found by folder or name, and another crate
  that writes it is `LangItemOutsideStd`. What is left is in TODO.md.

### f-strings
- 2026-12-28 `f"text {value}"` and `{value:?}` build an owned `str`, with calls into `std.fmt` that lowering writes. What is
  left is in TODO.md.

### Variant blocks
- 2026-12-28 `64942ec`, `b45ef64` and the commit of `->`: variant chains with `.else`, a function applied to the payload, and
  `->Variant{..}` (GRAMMAR 5.8). Typeck writes each as the `match` it stands for. What is left is in TODO.md.

### Slice 5: LLVM
- 2026-12-27 `92cdd07`, `7f9f856` Step 6: every test that runs a program also builds and runs its executable, which writes the
  same and ends the same way; the tester builds `output/<package>` with `--features llvm`.
- 2026-12-27 `182e41e` Step 5: a panic drops what is live, in the order of the interpreter, and `main` ends with status 101; a
  panic in a `drop` while that goes on aborts (status 134). A function of sol returns whether it is left for a panic; there
  are no LLVM landing pads. Not built: the location in the message, and `panic = "abort"`.
- 2026-12-27 `f25fa7f` Step 4: the heap: `[dyn]T`, `[]T`, owned `str`, drops and references to owned slices run.
  Executables were checked once for leaks with AddressSanitizer; the tests do not.
- 2026-12-27 `a5b65ca` Step 3: trait objects and their tables, `println` and `eprintln` through `Display`, `panic` of
  `std`, and a `main` that returns a `Res`, which ends with status 1 for an `Err`.
- 2026-12-27 `6240278` Step 2: values with parts at the offsets of the layout: structs, enums and `match` on them,
  references, and `&str` with `match` on text. No program can make another slice before the heap (step 4).
- 2026-12-27 `afc9ff5` Step 1: the backend crate, numbers, operators with their checks, jumps, calls, `extern "C"` and
  string literals; executables are compared with the interpreter.

### Slice 4: compile time
- 2026-12-27 `c93937e` Owned text at run time: `[]T.(list)` and its drop, `&owned`, `StringBuilder.push` and `pushStr`,
  `str.(builder)`, `toString`. The rest is in TODO.md.
- 2026-12-27 `6aca194` O161 and 2.4, first part: declared casts, the casts of a `distinct` type and who may write the
  one from the base, plain `todo()`. The rest is in TODO.md.
- 2026-12-27 `b19c6cb` 7, implicit traits: membership, attributes and faults, and generated `PartialEq` and `Debug` for
  structs. The rest is step 7b in TODO.md.
- 2026-12-27 `6172f42` 6b, what needs no tuples or array literals: `get`, `field.ty`, `This.(variant)` and
  `const match` on a type. The rest is step 6c in TODO.md.
- 2026-12-27 `d500eb0` 5b. Templates: a function whose `const` statements go by a type parameter or `This` is
  checked per instance.
- 2026-12-27 `b0b28f1` 6, first part: `X.type` on a known type, `name`, `isEnum`, `fields`, `variants` and
  `RuntimeTypeInfo`. The rest is step 6b in TODO.md.
- 2026-12-27 `58b91b4` 5. `const if`, `const for`, `const match`, `const { }` and `constPanic`, expanded by typeck.
  Templates over a type parameter are step 5b in TODO.md.
- 2026-12-27 `a9c6676` 4. Associated constants are any `const` expression and are checked when compiled, `int.MAX`
  and `int.MIN` exist, and a constant `limit` of zero is `ZeroLimit`. What is left of it is in TODO.md.
- 2026-12-27 `8995547` 3. An array length is any `const` expression of type `uint`: a constant, arithmetic, a call of a
  `const` function. What is left of it is in TODO.md.
- 2026-12-27 `c2c0880` 2. Constants are worked out at compile time on the interpreter: `const` expressions and functions,
  and the six `Const..` faults. What is left of it is in TODO.md.
- 2026-12-27 `8d7c5d4` 1. Package constants with a literal value are typed, lowered and run, also from another package, and
  assigning one is `AssignToConst`. A use runs the constant's body; a `Static` type with one address is not built.

### Clearer faults
- 2026-12-26 `d22a08b` A fault about a function marks its signature, not its block. A method block of an unknown type
  gives one `UnresolvedType`, at the type name.
- 2026-12-26 `277e53a` A method of an unknown type gives `UnresolvedType` only, not `UnknownName` as well.
- 2026-12-26 `c957fe0` 7. `explain <name>`, run as `cargo run -- explain <name>` since there is no `sol` binary yet. A name
  has a meaning, and a wrong and a right example when some source can show it. The `RustSpelling` tables of GRAMMAR 7.1
  are not printed: that is the Rust-spelling item (O142).
- 2026-12-26 `18bb82d` A modifier on a declaration (`mut struct`) is a fault and no longer a panic.
- 2026-12-26 `fd33606` 6. The right number of faults: the driver decides per item what is told. Still so: a body with any error
  gets no move or borrow checks, and one that does not parse gets no later faults at all, so a second mistake there shows only
  once the first is fixed.
- 2026-12-26 `01e7441` 5. Fixes: a similar name, `mut`, `&`, `.copy`, an empty impl. Not covered: a similar name for a variant, an
  associated item, a member of a package or a method of a bound or an object; `.copy` for a field or in the middle of an
  expression, and for `MoveOutOfBorrow`; the impl for a bound asked of a `dyn` or a supertrait. `.copy` is offered
  whether or not the type has `Clone`, and typeck does not type it yet.
- 2026-12-26 `81356a5` 4. The story of a borrow: where a value moved and why it was not copied; where a borrow starts and is used next; the
  end of the value and what the signature asks. The later use is the first one found from the fault on, one path of those
  there are. Not covered: `MoveOutOfBorrow` and `MoveOutOfDrop` say no more than before, and the type of a moved part is
  not named.
- 2026-12-26 `fb5b28f` `959499d` `aaf30e2` 3. The smallest span: a fault about a name marks the name, one about a value the value (also the last
  of a block), one of an impl the trait or the member.
- 2026-12-26 `011caac` `786c68e` 2. The facts in the messages: typeck and borrowck faults say the types and names they are about, and label the
  parameter, field, return type, declaration, bound or other impl. Not covered: a mismatch from a cast, a pattern, a written type argument or
  an operator says no asker; `CannotInfer`, `FloatToInt`, the lifetime and view faults and those of lowering are as before.
- 2026-12-26 `ac90d4a` `664784c` 1. The fault model: labelled places (also in another file), notes and fixes marked safe or suggested;
  the name in the header; tests of the whole text of a fault. `DuplicateItem` is the first to label a second place.

### Qualified type names
- 2026-12-26 `0f101b4` `adadb0f` A method head names its type through a package or a root
- 2026-12-26 `cae6ebe` `8c32ba4` Expressions start at `crate`, `crate.this` and `extern` too (GRAMMAR 5.43)
- 2026-12-26 `8bbe4f8` `ccf7fb4` A type is named through its package: `util.Point`, `crate.util.Point`, `extern.a.Point`

### Member types
- 2026-12-26 `e2873c1` O160: named through their owner, with its type parameters; `DuplicateItem`
- 2026-12-26 `46ab575` O160: the parser; `MisplacedMemberType`, `GenericMemberType`

### Local items
- 2026-12-26 `1f5bb2b` O159: an import inside a body (GRAMMAR 4.5)
- 2026-12-26 `8289b0b` `7f5d121` `886f7a7` O159: struct, enum, type declarations, methods and impls inside a body;
  `NonLocalImpl`
- 2026-12-26 `4dda4e9` Typeck to interpreter: nested functions run, generic ones too (GRAMMAR 4.5)
- 2026-12-26 `ed8d24d` Lowering: generic nested functions; types, traits and impls inside a body are left to a design question

### Code review 2
- 2026-12-26 `ddd0ca7` The tests it lists as missing; `MIN / -1` stays `Overflow`, as GRAMMAR names it, so M4 is left to whoever builds a
  release profile: that check is kept there
- 2026-12-26 `852ebd7` Y4: what cannot be typed of another crate's alias is a fault where it is named
- 2026-12-26 `efd6dd8` I6: the THIR, MIR and layouts of a crate are not `Option`s
- 2026-12-26 `d9539f4` `a9359f2` Y6: an operand is read through one reference; I5: a string literal ends where it ends
- 2026-12-26 `7eb7b24` I6: a `main` may return `Res<none, E>`, whose `Err` is printed and fails the run (GRAMMAR 5.19)
- 2026-12-26 `f1a3024` I6: `MissingMain` for a binary without `main`, `MainInLibrary`
- The rest of the review was fixed earlier; I2 and I3 are covered by borrowck and the reserved low addresses

### THIR to MIR
- 2026-12-26 `7caf939` Literals of another crate's structs and their field defaults
- 2026-12-26 `8d380fe` String patterns: a `switch` on a `&str` compares its bytes
- 2026-12-26 `eb20843` Names bound inside an or-pattern, in `match` and `is`
- Built in slice 1, moved here from TODO: the model and its printer, straight-line bodies, control flow, `match` on literals, structs, fields,
  methods and defaults

### Fault names
- 2026-12-26 `a603433` The fault names of O155 in typeck, layout and the parser, no longer hidden for `std`; `Debug.debug` and `Formatter&` (O158)
- 2026-12-26 `d23201d` Design questions answered (O154 to O158): implicit traits, fault names, the rules as built, small rules, formatting

### Loops
- 2026-12-25 `6a1ef90` Limited loops (O153, GRAMMAR 5.5): `for <head> limit N { } else { }` for `for cond` and `for { }`, `LimitWithoutElse`, `ElseWithoutLimit`, `BreakValueWithHead`, and the first warnings, `ZeroLimit` and `ContinueInLimitElse`, which stop nothing

### Heap arrays
- 2026-12-25 `91433c0` `[dyn]T`: `unsafe` blocks and functions, `PtrMut<T>` and `sizeOf<T>()`, `malloc`, `realloc` and `free` with a heap in the interpreter, `[dyn]T` as `std.collections.DynArray<T>` with `push` and `pop` in sol, and `a[i]` on it. What is left stays in TODO

### Slice 1: fizzbuzz (started early)
- 2026-12-26 `31e91fb` The HIR keeps the written types of closure parameters (GRAMMAR 5.10)
- 2026-12-26 `297e427` `ShadowedName` for a local that hides a function or constant of the package, an import or a prelude type (GRAMMAR 4.1)
- 2026-12-24 `62783ed` A default value can use the parameters before it (GRAMMAR 5.38): lowering, typeck and the MIR builder
- 2026-12-24 `c6f610e` The interpreter (`crates/sol_mir/interpreter`; steps `91b4434`, `cae6441`, `33376aa`, `b53a600` with the casts of `b991e9b`, `c24a941`): numbers, structs, references and text in byte-addressed memory, calls into `std`, `extern "C"` blocks and host functions, the C types of `std.ffi`, `println` and `printInt`, and the tester runs `main`, so fizzbuzz runs. What is left stays in TODO
- 2026-12-24 `6d1ec6b` Layout with a `Target` (`crates/sol_mir/layout`; steps `782fd61`, `00714c9`, `6929bb6`, `36343d9`): size, alignment and field offsets on 64-bit and 32-bit, fields of structs and tuples reordered largest alignment first, `InfiniteSize`, printed to `visualize/layout.solc`. Enums and what else is left stay in TODO
- 2026-12-24 `7e4a8a3` The HIR printer (`hir::visualize`): the desugared tree with a `// desugared: ..` comment on desugared lines
- 2026-12-24 `75d2c54` The HIR model (`crates/sol_hir/hir`): resolved paths, types, patterns, expressions, item signatures, body arenas, the per-crate store
- 2026-12-25 `30083e9` Design question answered (O152): a reference from a pointer takes its lifetime from an anchor (`asRefIn`, `asMutIn`, `asStatic`); no unbounded lifetimes
- 2026-12-23 `87194f0` Design question answered (O148): a method on a plain alias is judged and attached as one on the type it names; `distinct` is a local type
- 2026-12-23 `cea7d24` Design question answered (O147): two members of one owner with one name are a `DuplicateItem`
- 2026-12-23 `6d0b37f` Design questions answered (O144, O145): `UnterminatedComment`; `**` and `&&` at the start of a line continue the previous line
- 2026-12-20 `dbb074a` Resolve: `ShadowsStandardMethod`, a method of this crate that shadows a std method of the same type
- 2026-12-20 `97f1a6d` `Compiler` struct (parse, collect, resolve) replaces the free functions
- 2026-12-20 `2792d5d` Resolve: attaching members (`attach_members`, `OrphanMethod`, `UnresolvedType`)
- 2026-12-20 `23ae4b3` Resolve: lazy import resolution (explicit imports, globs, re-exports, cycles, prelude), `check_imports`; collect: `PackageItemClash`
- 2026-12-20 `da0e4df` Resolve: the path walk over `DefMap`s (crate, `crate.this`, extern roots, packages, items, members)

### Slice 0: collect and the front door
- 2026-12-26 `87bac7f` The old struct literal `Data{..}` and `union` are gone from the tokenizer, parser, AST, collect and lowering; the frozen fixture `fixtures/simple` writes `Data(..)` and `enum`. The string fault helpers of the compiler tests are typed with `TypeFaultTag`
- 2026-12-25 `481de6c` The embedded `std` (from `5be123d`): the crate is read from `<std>` through a `MemoryFileSystem`, `build.rs` lists its files
- 2026-12-24 `782fd61` `Target { pointer_width, endianness }` (`vocab`), taken by the `Compiler`; `int` and `uint` follow it in typeck
- 2026-12-24 `f7fbadb` Parser catch-up with the grammar (O111 to O142): `sol`, `tally` and `gol` parse and resolve with 0 faults, including the gol forms (`sol { }`, `f".."`, `&expr.method()[..]`, `move Fn{..}`, `async Fn{..}`) and the proposal syntax of GRAMMAR 10 to 12 (parse only). Left in TODO: removing `Data{..}` and `union`
- 2026-12-19 `4e72c64` The `DefMap` printer and its snapshot test
- 2026-12-19 `ea3abe2` Collect: the walker that fills the `DefMap` from parsed files
- 2026-12-19 `afbbc61` Collect: the `DefMap` model with the `DuplicateItem` check
- 2026-12-19 `91f540f` `FileSystem` trait (disk and in-memory); discover and `parse_crate` over it
- 2026-12-19 `f3da78a` `CompileFault` plumbing

### Parser
- 2026-12-19 `5a849e0` Destructuring in declarations and `for` patterns
- 2026-12-19 `8cef6c2` A line starting with a binary-only operator continues the previous line
- 2026-12-19 `7c40141` `parse_crate` walks `src/` (and `tests/` in test mode)

## Design

- 2027-01-02 `pub mut` fields (O189): assignable wherever readable, assigning implies reading, and the warning
  `RedundantVisibility`. This commit.
- 2027-01-02 References to owners (O188): a concrete `&str` is the view, `&mut str` refers to the owned `str`, generic
  `&T` refers to the owner; `T..` is the contents of any `T`, so `Map.get(key &K..)` takes a literal. It answers the
  question "A reference to an owned `str`": `replace(&mut text, ..)` replaces the whole string. This commit.
- 2027-01-01 `RcMut`, `ArcMut` and `ArcRw` (O187): plain aliases with the cast `This.(value T)`. This commit.
- 2027-01-01 `Path` is owned and `&Path` borrows it (O186), with `PathBuilder`; `PathBuf` is gone. This commit.
- 2027-01-01 Rust names that did not fit (O185): owned `CStr` with a one-pointer `&CStr`, `DenseMap`, `SortedMap`,
  `SortedSet`, `displayStr()` and `readToStr`. This commit.
- 2027-01-01 `AutoCopy` is `AutoClone` (O184): `trait AutoClone: Clone {}`, as Rust's `Copy: Clone`; `Clone` and
  `.copy` keep their names. This commit.
- 2026-12-30 serde is a crate of its own (O183): outside `std` and the prelude, as in Rust; SERDE.md is its draft, parked
  until the compiler in sol has dependencies. This commit.
- 2026-12-30 Printing stays in the prelude (O182): `print`, `println`, `eprintln` and `dbg`, ambient, as in Rust. This commit.
- 2026-12-30 Methods of every slice (O181): written once on `[..]T`, reached from every array type by method lookup; a
  method block with generics in front only in `std` (`ForeignInherent`), and never on a bare parameter (`BlanketInherent`).
  This commit.
- 2026-12-30 Six questions from updating the samples answered (O180): test files a layer above their package, a field and a
  method may share a name (`FieldNotMethod`), `str` and `&str` compare and `assertEq<L, R = L>`, defaulted type parameters
  before literal defaults, `where This: Sized` implied for excluded methods, `unreachable` with a message, `UseMapForm`. This commit.
- 2026-12-30 Design questions answered (O179): captured `AutoCopy` values are borrowed unless `move`; `t.0.1` splits;
  `char.(65)` stays `LossyCast` and there is no cast between `char` and a float (`NoCast`); the arms of an unused `match`
  still agree; `&T` compares by its pointee. This commit.
- 2026-12-30 The bootstrap rule: the Rust compiler freezes at a checklist (one feature unfrozen per gap, the user decides),
  `std` with it; the documents, `std` and the samples move to a new sol repository and this one becomes `solang-rust`; after
  stage 2 and stage 3 agree the Rust compiler retires, releases build the next version, and the chain runs in CI as an
  audit (pipeline plan). This commit.
- 2026-12-30 How the compiler in sol reaches LLVM: text IR through a bundled, pinned `clang`, `lld` and MinGW sysroot, the
  Rust compiler printing its inkwell module to the same path, determinism tested with `SOL_HASH_SEED`, and the C API
  once the FFI is mature (pipeline plan, PROJECT.md 6 and T6). This commit.
- 2026-12-30 Capabilities decided in part (O178): no ambient IO, `main(sys System)`, arguments ambient, one type per
  capability with a private backend and test backends; `holds` dropped; narrowing, grants and the `build.sol` sandbox wait.
  This commit.
- 2026-12-29 Design questions answered (O172): `E.VARIANTS`, floats and C types, `tryFrom` with a float, `Debug` of text
- 2026-12-28 Design questions answered (O163 to O168): formatting, reflection, `distinct` references, constants, calls and defaults, small rules. What is left to build is in TODO.md.
- 2026-12-23 `9ec2647` gol: every sol crate usable from gol (G20 to G26)
- 2026-12-23 `68d2adb` gol: the way into sol is spelled `sol { }` and `Sol<T>` (G19)
- 2026-12-23 `656694b` Strictness is opt-in (S20)
- 2026-12-21 `13d1b05` gol designed (G1 to G18) with the `testSolang/gol` sample
- Up to 2026-12-23 The core of GRAMMAR.md, sections 1 to 9 (O1 to O142), frozen for v0
