# TODO

What is left to build and decide for sol (and later gol). When an item is done, **move it to [TODO-DONE.md](TODO-DONE.md)**
with the date and the commit; do not tick it here. The full plan for each slice is in `docs/compiler-pipeline-plan.md`
(gitignored, local only); the language is `GRAMMAR.md`, gol is `GOL.md`, the prelude `docs/PRELUDE.md`.

**The core (GRAMMAR sections 1 to 9) is frozen for v0.** Change it only when the implementation finds a real problem,
and record the change as the next O-decision (O143 onwards).

## Implementation: sol, slice by slice

Each slice ends with a running program and tests. The parser grows when a slice needs new syntax, failing tests first.

### Slice 0: collect and the front door
- [ ] Remove the old struct literal `Data{..}` (`ExpressionKind::Struct`) and `union` (`StatementKind::Union`) from the parser and AST. The frozen compiler fixture `crates/compiler/src/tests/fixtures/simple` and some parser tests still use them, so remove them together with a fixture decision.
- [ ] The embedded prelude loader (virtual paths `<prelude>/io.sol`); in progress in the implementation session (`standard.rs`)

### Slice 1: fizzbuzz
- [ ] **Lowering, what is left** (every package item is lowered, see `crates/sol_hir/lowering`): types, traits and impls declared inside a body, and generic nested functions (both report `NotYetLowered`), the legacy `Data{..}` and `union`, a `ShadowedName` for a local that hides a function or constant of the package, parameter types of closures, destructuring package constants, `invariant` and `law` (GRAMMAR 10, proposals: they report `NotYetLowered`).
- [ ] **`std` stubs, what is left:** the prelude names types, traits and functions only, with placeholder bodies; container and text methods (`Map.insert`, `str.len`, ..) come when typeck needs them. `Dir`, `IoFault` (GRAMMAR 11), `Gen`, `Arbitrary` (GRAMMAR 12) and gol's `Sync<T>` and `Sol` are left out.
- [ ] Typeck for non-generic code: builtin operators, literal defaults; `UntypedGenerator` and `UntypedEmptyArray` (GRAMMAR 5.7, nothing reports them yet). Crates `crates/sol_thir/{thir,typeck}`; `std` signatures are read on demand and its bodies are not checked; fizzbuzz uses a condition loop (`for i <= 100`) until traits exist. One commit per step:
  1. the type model, the type of each item, a minimal THIR and its printer (built: `typeck::check_crate`; structs, functions, methods, aliases and constants with a written type, everything else is `NotYetSupported`)
  2. literals, locals, operators, `int`/`f64` defaults (`MismatchedOperands`, `LiteralOutOfRange`) (built for function bodies and constants; `int` and `uint` follow the target since layout step 1; default values are checked since step 5)
  3. calls, returns, struct literals, fields, methods (`UntypedReceiver`) (built; `UntypedReceiver` has no case yet, since every value that exists so far has a type once its numbers are defaulted: it comes with closures and generics. Not built: default values are still not checked, calls of closures and of function values, type arguments, `&value`, the `&mut` to `&` coercion, constants used by name)
  4. `if`, loops, `break` values, `never`, `match` on literals (built, with `NonExhaustiveMatch` and `MutBindingInRefMode`. Not built: variant, tuple and struct patterns, `is`, `for .. in`, labelled blocks, the `UnreachableArm` warning)
  5. `NotYetSupported` for the rest, run by the `Compiler`, tried on `testSolang/compiler` (built: the `Compiler` runs typeck for every crate but `std`, default values are typed, and the tester writes `visualize/thir.solc`)

  Left of this item: `UntypedReceiver`, `UntypedGenerator` and `UntypedEmptyArray` (no case reaches them yet).
- [ ] Lower THIR to MIR. Crates `crates/sol_mir/{mir,builder}`; MIR is generic-ready but slice 1 lowers only what typeck types, so every value is copied and nothing is dropped (moves and drop elaboration are slice 3). A body with an `Error` node is not lowered. One commit per step:
  1. the model and its printer: locals (`_0` is the return value), places (a local, then fields and dereferences), operands, rvalues, basic blocks; terminators `goto`, `switch`, `call`, `assert`, `return`, `unreachable`, `drop`, `resume`. `call`, `assert` and `drop` have an unwind edge from the start (built: `mir::Mir` and `mir::visualize`)
  2. straight-line bodies: literals, locals, `:=`, operators, assignment and compound assignment, calls, and the `assert`s for overflow and division by zero (GRAMMAR 5.15); run by the `Compiler`, printed by the tester to `visualize/mir.solc` (built: `builder::lower_crate`, kept in `CrateData`. A body with anything of a later step is left out without a fault; calls that omit a default wait for step 5, calls that never return for step 3. The checks are those of a debug build: release wrapping needs a profile)
  3. control flow: `if`, loops, `break` with a value, `continue`, `return`, `never`, the short circuit of `&&` and `||` (built; what follows a jump is not lowered, so borrowck (slice 3) will not see it)
  4. `match` on literals: ranges, or-patterns, bindings, guards (built: arms are tried in order. String patterns are left out until text can be compared, and so is a name bound inside an or-pattern)
  5. structs: literals with defaults and `..base`, fields, methods with their `&this`, default values of parameters (built. A default is written out where it is left out; one that needs itself is left out of the MIR. Calls and literals of another crate's functions and structs are left out: typeck keeps only this crate's items in the THIR, which changes when `std` bodies are needed for `println`)

  Left of this item: calls and literals of other crates, string patterns, names bound inside an or-pattern.
- [ ] **Layout, what is left** (`crates/sol_mir/layout`, each comes with what first needs it): enum tags and payloads, niches, `#[repr(..)]`, generic types. `#[repr("C")]` keeps the written order of fields; a primitive is aligned to its size, on 32-bit too, and LLVM has to agree (slice 5). For enums, when typeck types them (decided with the user): a tag the compiler chooses is the smallest that fits (none for one variant, `u8` up to 256 variants, `u16` up to 65536, else `u32`), and each variant's fields may use the padding after the tag. With `as T` of an integer the tag is the value, and `#[repr("u8")]` and so on set the size (GRAMMAR 5.31).
- [ ] **The interpreter, what is left** (`crates/sol_mir/interpreter`; each comes with what first needs it). Every item below that is not typed is `NotYetSupported`:
  - calls into another crate that leave out an argument with a default;
  - `extern "C"`: more host functions than `abs` and `write` (`write` takes the standard output only), calls of `unsafe` ones (with `unsafe` blocks; `write` in `std.io` should then be `unsafe`, GRAMMAR 5.21), `MissingBody` for a bodiless function outside a block;
  - C types (GRAMMAR 5.21, O149): `tryFrom` and `lossy`, `CVoid`, `PtrMut`, `CStr`, `CString`, variadics `..` (O150), `c""` literals (O151, 5.24); `Target` has no operating system, so `CChar`, `CLong` and `CWChar` are those of Linux on x86;
  - pointers and slices: making a `Ptr` of anything but `u8`, the pointer methods, `Ptr<u8>.(&[N]u8)`, the base cast of `distinct` types other than `str`, `len()` of arrays that are not slices;
  - `this` in the default value of a method parameter.

  Printing goes through `Display` since step 11 of slice 2. An integer is written one digit per call with a `match` for the digit, not the `[20]u8` buffer of the pipeline plan, which needs arrays and indexing first.

- [ ] **Code review 2, what is left** (`docs/review.md`): Y4 (with step 4 of slice 2 or before); the rest of I6 (`MissingMain` for a `main.sol` without any `main`, `MultipleMain`, `MainInLibrary`, checking a `Res<none, E>` result once it is typed, and the always-`Some` fields of `CrateData`); the findings under "Smaller"; and the tests it lists as missing.

### Slice 2: traits and operators
One commit per step, each test-first and ending with a program that runs or is rejected by its fault. The finish: a generic `struct` and
function, a trait with a default body implemented for a user type, `==`, `<`, `+` and `max` on that type, a call through `&dyn Trait`, and
`println` of the type through its `Display`, run by the interpreter.
Implicit impls (GRAMMAR 5.14) are slice 4, so a type here writes `impl PartialEq` itself.

- [ ] **1. MIR scopes** (review 2, M3): `StorageLive` and `StorageDead`, a span on every local, and a first assignment told apart from a
  later one, so that a local declared in a loop is not assigned twice. Drops and cleanup blocks stay in slice 3.
  (Built: `StatementKind::StorageLive` / `StorageDead`, also on `break`, `continue` and `return`; a write after `StorageLive` is the first.
  A local of a default written into a caller still has the span and name of the callee.)
- [ ] **2. Types that hold types** (review 2, Y3): type parameters and type arguments in `thir::Type`, inference variables inside structure,
  and an occurs check. A literal stays undecided through `&`, `*` and fields (GRAMMAR 5.24: `x := 5`, `r := &x`, `y u8 := x`).
  (Built: `Type::Parameter` and arguments of `Type::Named`, which nothing writes until step 3; `Slot::Holds` in `infer.rs`. A method call,
  a field and a cast still decide their receiver or source first.)
- [ ] **3. Generic functions and structs without bounds:** the body is checked once against the parameters; arguments written `<..>` or
  inferred (`SpacedGenericArgs` is the parser's). Also `?T` for a parameter, `Sized` by default.
  (Built in typeck, with `?T` read as `T: ?Sized`. Generic bodies and calls are not built into MIR before step 4. Left open: the parser
  reads no `List<int>.make()`, a `?Sized` parameter used by value is not rejected, and default type arguments (`<R = This>`) are not typed.)
- [ ] **4. Monomorphization** (new crate `crates/sol_mir/mono`): from `main`, one concrete program with **one** type table for all crates, since
  an instance of a `std` generic may name a type of the user. Layout and the interpreter read only that. `InstantiationTooDeep` at 128
  (pipeline plan). This also covers calls into another crate that omit a default.
  (Built. A default that is not written out in place is a body of its own, called as `name::default0`. Left open: no test calls into another
  crate with a default omitted, the limit is fixed at 128 until `Sol.toml` is read, and a default whose type names a type parameter of a
  generic function cannot be omitted.)
- [ ] **5. Traits and impls:** trait items, `::impl`, the compact and stacked forms, default bodies, calls of methods of traits in scope.
  `MissingTraitMethod`, `OverlappingImpl`, `AmbiguousMethod`, `FieldMethodClash`, `OrphanMethod` for impls.
  (Built. Left open: generic traits, supertraits (step 6) and associated types (step 7) are `NotYetSupported`; a default method cannot call
  another method on `this` before step 6; `Trait.m(x)` and `Type.Trait.make()` are not typed, so an `AmbiguousMethod` cannot be resolved yet;
  a trait imported under another name is not seen as in scope; type arguments on a call of a default method are not typed.)
- [ ] **6. Bounds:** `<T: Trait>`, `where`, supertraits, methods called on a parameter, resolved to an impl at monomorphization. `impl Trait` as a parameter type is an
  unnamed generic parameter with that bound, not `dyn` (GRAMMAR 3).
  (Built: a method of a bound is called on a parameter, also through supertraits and in default methods; `impl Trait` and `&impl Trait`
  parameters; monomorphization picks the impl's method. Left open: the parser reads no bounds in an impl head (`Wrap<T: Area>::`,
  `<T: Area> T::`), so impls cannot ask bounds and there are no blanket impls; bounds on a struct, bounds with type arguments and
  `This.method()` without a receiver are not typed; `UnsizedByValue` is not checked.)
- [ ] **7. Associated types:** `type Output`, `This.Output`, `type Output := ..` in an impl, `AssocTypeDefault`.
  (Built: `type Item` in a trait, parsed to the HIR; `This.Item` and `T.Item`; monomorphization takes the impl's type. Left open: bounds on
  an associated type, bindings in a bound (`T: Get<Item = int>`), an associated type of a type argument that is not decided before the result
  is used, and `This.Item` outside the signatures and bodies of a trait or an impl.)
- [ ] **8. Enums:** typed, laid out (the tag decided under "Layout, what is left"), constructed, matched by variant, `is`, and `?T` as the
  enum it is, generic ones (`Res<T, E>`) included, and `?`. Needed here because the default bodies of `PartialOrd` are
  `partialCmp(..) is Some(.Less)`, and `fmt` returns `Res`.
  (Built: variants are made by their enum (`Shape.Rect(w: 1, h: 2)`, `Some(1)`), matched and tested with `is`, nested and through
  references; `?T` is `Option<T>`; `.Some(x)` and `.None` take the enum from the expected type; `?` returns the same-named `#[pass]` variant; layout, MIR and interpreter. Open: `as T` values and `#[repr]`, reflection (`VARIANTS`, `tryFrom`, `T.(e)`),
  `shared` and view enums, bounds on the parameters of an enum, variant access blocks (`x.Some{..}`), names bound in an or-pattern, a
  cast of the payload in `?`, an enum as a `const`.)
- [ ] **9. Operators through impls:** `std.ops` with `Add` to `Shr`, `Neg`, `Not` and `*Assign`, bound by `#[operator]` (O143:
  `OperatorOutsideStd`, `OperatorNotOnTraitMethod`, `UnknownOperator`, `DuplicateOperator`, `MissingLangItem`); impls for the primitives in
  `std` with the builtin path kept as the fast one; `==`, `<` and the compound fallback (O54) on user types; `max` and `min` run.
  (Built: the operators of user types and of bounded type parameters, `!` included; the fallback; the impls of the primitives in
  `std.ops` and `std.cmp`. A type parameter of a trait declared `= This` is `This`. Open: prefix `-` on user types (see the design
  questions), an impl or bound with type arguments (`Point::impl Add<int>`), `*Assign` impls for primitives, `[]` (`Index`), operators on
  `&str` and other `distinct` references, and `T.Output` while `T` is only an undecided number (`twice(21)`).)
- [ ] **10. Trait objects** (GRAMMAR 5.18, decided with the user to be in this slice): `&dyn Trait` and `&mut dyn Trait`, coercion where the
  expected type names it, upcasting to a supertrait, vtables in the MIR, layout and interpreter; `NotCallableOnDyn`, `NotObjectSafe`,
  `UnspecifiedAssocType`, `UnsizedByValue`. `*dyn` and `Rc<dyn ..>` need a heap and are not in this slice.
  (Built: all of the above, with `UnsizedValue` for a `dyn` that is not behind a reference; `where This: Sized` in the
  parser and HIR, written in `std.ops` and `std.iter`. Open: `dyn A + B` and marker bounds; a method that names `This` (see the design questions); a field initialiser is coerced like an argument
  but has no test, as view structs are not typed.)
- [ ] **11. Printing through `Display`:** `Sink`, `Formatter` (a view struct, typed without borrow checking), `Display` impls for the
  primitives and `&str` in `std`; `println(value impl Display)`, `print` and `eprintln` through a console sink (the host `write` takes
  the error stream too). `printInt` goes. `toString`, `pad` and f-strings stay stubs: they build an owned `str`, which needs a heap.
  (Built: all of the above, the impls being those of the integers, `bool` and `str`; `&T` is `Display` when `T` is; view structs are
  typed; a variant with a `none` payload is written `.Ok`; a struct literal's fields take trait objects. Open: `println()` alone (see the
  design questions), `Display` of `char` and the floats, and a sink of a user's own, which needs a `Formatter` built outside `std.fmt`
  (the field is private, and another crate's struct literal is not lowered).)
- [ ] **12. Cleanup:** `Ptr<T>` is the prelude's generic type, not a builtin; `str::len` in sol; methods on primitives.
  (Built: `Ptr<T>` is `std.ptr`'s generic `distinct uint`, one word as a C pointer, which the real FFI of the pipeline plan hands to C as it
  is; `distinct` types take type parameters; `str::len` and `impl Len` in `std.str`; `abs`, `min` and `max` of the numbers in `std.num`.
  After the step: associated constants (GRAMMAR 2.3 and 5.13) through every stage, their value a literal until the constant evaluator of
  slice 4, and `NotObjectSafe`; `MaxValue` and `MinValue` in `std.num`, without `int`.
  Open: `pow`, `root`, `sqrt`, `floor`, `ceil`, the methods of `char`, `f64.NAN` and the like, `T.parse`, and a pointer made from
  anything but a text.)

Not in this slice: `Deref`, `impl Trait` as a return type, implicit impls, `const` impls, `Index`, iterators and `for .. in`, closures.

### Heap arrays: what is left of `[dyn]T`

The five steps are built (TODO-DONE.md), and since slice 3 step 4 an array is freed.

- `Index` and `IndexMut` (GRAMMAR 5.15), so that other types than `[dyn]T` are indexed; needs traits with type arguments in typeck.
  `a.get(i)`; ranges (`a[1..3]`).
- `tryPush` and `reserve`, method blocks on an array type (`[dyn]Fault::impl ..`), the slice of an array (`&xs` as `[&]T`), and an OOM
  test, which would take 64 MiB of pushes.
- `unsafe trait` and `unsafe impl`, `unsafe` casts, and the `&mut` base cast of a `distinct` type that needs `unsafe`.
- Pointers: `add` panics on overflow instead of wrapping; `alignOf`, `isNull`, `null`, `addr`, `offset` and the rest of GRAMMAR 5.31; the
  casts between a pointer and `uint` are typed in `std` only.
- Anchored slices (O152, GRAMMAR 5.31): `sliceIn`, `sliceMutIn` and `sliceStatic`, which need a slice made of a pointer and a length
  in the MIR. `asRefIn`, `asMutIn` and `asStatic` are built (slice 3 step 7).
- `free` and `realloc` over `PtrMut<CVoid>` as GRAMMAR 5.21 writes them, which needs `CVoid`.
- Array literals (`[dyn]int.[1, 2]`), which GRAMMAR 2.4 builds through iterators, and `*T` with `new`.

### Slice 3: ownership

One commit per step. Steps 1 to 5 and 8 have their fault names in GRAMMAR; those of 6 and 7 were given while implementing (see the design
questions).

- [ ] **1. `AutoCopy`:** which types are copied. Nothing changes behaviour yet.
  (Built: typeck knows it for the primitives, `&T`, the C types, and tuples, `?T` and `Res` of such parts; `std` says it for `Ptr<T>` and
  `PtrMut<T>`; a struct, enum or `distinct` type says `impl AutoCopy`, and each of its parts has to be one. Open: an impl for some type
  arguments only (`Pair<T: AutoCopy>::{ impl AutoCopy {} }`, GRAMMAR 2.3), which needs bounds on the parameters of a head in the parser,
  and typeck to hold an impl to its bounds; so a generic type of the program is one only if `T` does not matter.)
- [ ] **2. Moves:** a MIR operand is a copy or a move; a new stage checks the generic MIR for `UseAfterMove` (also after a move on one
  branch or in a loop, and of one field) and `MoveOutOfBorrow` (`xs[i]`, `*r`, a field behind `&`). `std` and the samples stay clean.
  (Built: `crates/sol_mir/borrowck`, over `Operand::Move`; typeck records in each THIR body which of its types are moved. A read through
  a pointer is a bit copy. Open: a generic type cannot give a `T` by value from `&this`, as a head takes no bounds yet (step 1).)
- [ ] **3. `Drop`:** the trait, `drop` and `forget`, drops in the order of GRAMMAR 5.16 with flags for a value moved on one branch, run
  by the interpreter; `DropAutoCopy`, `ExplicitDrop`, `MoveOutOfDrop`.
  (Built: the builder drops at every scope exit and before an assignment, `borrowck::elaborate_drops` takes out or flags the drops of
  what was moved, and mono writes a function `Drop<T>` for each type that has something to drop, so the interpreter only runs calls.
  A guard sees the names that move through a `&`, and they are moved once it holds. Open: `onExit` waits for closures; a `match`
  with a guard that may write is not lowered when its value needs dropping and can be written (a `mut` local, behind `&mut`).)
- [ ] **4. Free the arrays:** `[dyn]T` drops its elements and frees its buffer, in sol; the interpreter reports what is still allocated at
  the end of a run. The test of a copied array changes from `UseAfterFree` to `UseAfterMove`.
  (Built: `impl Drop` on `DynArray` in `std.collections`; a finished run gives its `Leftover`, which the printing tests require to be
  empty and the tester prints. The test of a copied array changed with step 2.)
- [ ] **5. Lifetime syntax in typeck:** `MissingLifetime`, `UndeclaredLifetime`, `SingleUseLifetime`, `UnusedLifetime`, `LifetimeCount`,
  `MissingViewMarker`, `NotAView`, `ViewMarkerOnName`, `MutBorrowsView`, and the elision rules of GRAMMAR 3.1 on the signatures.
  (Built: typeck checks the types as written, so no lifetime reaches the THIR yet; view enums type; `where 'b: 'a` parses. Elision is
  only checked for a result with nothing to borrow from: which input a result borrows from is recorded with step 7, which reads it.
  Open: bounds of `dyn`, `impl` and `Fn(..)` are not looked into; view aliases and trait lifetimes in a bound are
  `NotYetSupported`.)
- [ ] **6. Borrow conflicts:** `&mut` beside any other use, and a change or move of what is borrowed, a borrow ending at its last use.
  (Built: `borrowck::check_borrows` on the MIR with its drops elaborated; `BorrowConflict` and `MoveWhileBorrowed`; two-phase
  borrows for the `&mut this` of a method; copying a `&mut` lends it. Through a call, the signature says what a result borrows
  (step 7). Open: dropping a value that holds references counts as a use, also a
  `[dyn]&T`, which Rust would let pass; loops over items are not typed yet, so borrows in them are not tried.)
- [ ] **7. Lifetimes checked:** a reference does not outlive what it refers to, through calls by their signatures, view types (O133, O138,
  O140) and `T: 'a`.
  (Built: typeck reads from each signature, written lifetimes and elision, what of every argument can reach the result, a `&mut`
  argument, or has to be `'static` (`thir::Borrowing`); `check_borrows` uses it at calls and holds each body to its own;
  `BorrowOutlivesValue` and `LifetimeMismatch`; `asRefIn` and `asMutIn` borrow their anchor (O152). Open: a signature with `dyn`,
  `impl`, `Fn(..)` or a type alias is not read, so anything comes out of anything and only locals are checked; lifetimes written on a
  local in a body are not checked; bounds in a block's head are not read; an impl's signature is not held to its trait's; a generic
  call of a trait method borrows nothing of `this` for an associated type that an impl gives as `&T` (design question).)
- [ ] **8. Unwinding:** a panic runs the drops on its way out (GRAMMAR 5.30).
  (Built: every call, check and drop has an unwind path in the MIR, which borrowck elaborates like any other drop; `panic`, `todo`,
  `unreachable` and an index past the end are panics now; a `main` that panics ends the tester with 101; a panic in a `drop` while
  unwinding is `PanicInPanic`. Open: the location of a panic; `catch`, `setHook` and `PanicInfo`; `panic = "abort"`;
  `assert` and its relatives are still `todo()`, so they panic whatever they are given.)

### Limited loops: what is left of O153

`for <head> limit N { } else { }` is built for `for cond` and `for { }` (TODO-DONE.md). Left: a loop over items is not typed yet, so
neither is `it` in its `else`; `ZeroLimit` is seen for a `0` that is written there, not for a `const` that is zero (slice 4).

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

- [ ] `testSolang/sol` (the calc sample) compiles and its tests pass
- [ ] `testSolang/tally` compiles without sections 10 to 12 (or with them, if they are accepted by then)

## Parked, and until when

- [ ] **Contracts (GRAMMAR 10), capabilities (11), strictness levels (12):** decide after slice 3 runs; the borrow checker
  will change what is cheap to check. Prune them when deciding (the simplicity score).
- [ ] **gol (GOL.md):** start after slice 3 runs; gol lowers onto sol, so the borrow checker's lessons change its lowering first.
- [ ] **gol: generics across the boundary** (GOL.md 11): whether a generic gol function can be called from sol, and how a sol
  generic instantiated with a `shared` type is laid out. Decide when gol starts.
- [ ] **gol: the collector, `Sync<T>` locking, `gol explain`** (GOL.md 11): when gol starts.
- [ ] **The agent reference page** (GRAMMAR 9, open list): once `testSolang` compiles and passes.
- [ ] **std packages beyond the prelude** (docs/PRELUDE.md 8): drafted when a sample needs them.

## Design questions found while implementing

- GRAMMAR 5.16 says `a = b` drops the old value of `a`. Through a `PtrMut<T>` the memory may hold nothing yet, as in `push`, so the
  compiler drops nothing there (writing through a `&mut` does drop). Is that the rule? Should `ptr.write` and `*ptr = value` differ?

- Borrow conflicts (decided by the language's author while implementing, to be written into GRAMMAR): the rules are Rust's (a borrow
  ends at its last use, two-phase borrows); `BorrowConflict` is a use that is at odds with a live borrow, and a write to what is
  borrowed; `MoveWhileBorrowed` is a move of it. `UseAfterMove` is named only in passing (5.25).
- Lifetime faults (decided by the language's author while implementing, to be written into GRAMMAR; 5.31 only says "a borrow error"):
  `BorrowOutlivesValue` is a reference that is kept longer than what it refers to (a returned reference to a local, a local that ends
  while it is referred to, a local where `'static` is asked); `LifetimeMismatch` is a relation between lifetimes that does not hold
  (returning, or putting behind a `&mut`, what the signature does not say lives long enough; `T: 'a`).
- May an associated type leave a lifetime out, as in `type Item := &T` for `get(&this) This.Item => &this.value`? Rust says no. The
  compiler reads it as if the method wrote `&T`, so it borrows from `this`.
- GRAMMAR does not say which types are `AutoCopy` without saying so. The compiler takes Rust's answer: the primitives, `&T`, the C types,
  and tuples, `?T` and `Res` of `AutoCopy` parts (`Ptr<T>` by 5.31). Arrays `[N]T` are not typed yet. No fault name either for
  `impl AutoCopy` on a type with a part that is not one; it is `NotYetSupported`.
- GRAMMAR 4 gives an associated type in a trait an optional default (`[ ':=' type ]`), 5.18 and O59 say it may not have one
  (`AssocTypeDefault`). The compiler parses it and reports `AssocTypeDefault`.
- GRAMMAR names no fault for an impl without an associated type of its trait, or with one the trait does not have; both are
  `NotYetSupported` for now.

- GRAMMAR names no fault for a type that does not implement a bound of the type parameter it takes the place of, or a supertrait that an
  impl's type does not implement; both are `NotYetSupported` for now.

- GRAMMAR 5.18 and PRELUDE write `fmt(&this, f &mut Formatter)`, but `Formatter` holds a `&mut dyn Sink`, so by 3.1 it is a view and is
  written `Formatter&`. Until decided, `Formatter` may be written without its `&`.
- Does a type alias of a reference need the `&` (`type Text& := &str`)? 3.1 says an alias declares lifetimes, but only structs and enums
  are said to be views. Until decided an alias may leave a lifetime out.
- 3.1 says what `MutBorrowsView` is for a view with one lifetime. Is `&'a mut Pair&['a, 'b]` in a type with several a fault too? It is
  accepted.

- GRAMMAR 5.18 does not say whether a method that names `This` beyond its receiver (`eq(&this, other &This)`, `self(&this) &This`) is in a
  trait object. Calling one through `dyn` is `NotYetSupported`. No fault name either for a type without the impl that is made an object, or
  for a `where This:` bound other than `Sized`.

- GRAMMAR 5.18 names the fault for impls that can overlap `OverlappingImpls`, 5.26 names it `OverlappingImpl`. The compiler uses `OverlappingImpl`.
- GRAMMAR 5.15 (O143) binds an operator by its token, but prefix `-` (`Neg`) and binary `-` (`Sub`) have the same one. Which text binds
  `Neg`? Until it is decided `Neg::neg` is not bound and `-point` is `NotYetSupported`.
- No fault name for `.Variant` where no enum is expected (`x := .None`); the compiler reports `NotYetSupported`.
- No fault name for a variant pattern with a field the variant does not have, or one that leaves fields out without `..`; the compiler
  reports `NotYetSupported`. The same for a type argument of an enum that nothing decides (`x := None`).
- GRAMMAR 2.7 names no fault for a positional argument of a variant with named fields; the compiler uses `StructPositionalArg`.
- GRAMMAR 5.11 puts `NoValueVariant` and `ManyValueVariants` at the declaration of a type that is used with `?`; the compiler reports them
  at the `?`, which is where the use is seen.
- GRAMMAR names no fault for a method in a trait impl that the trait does not have, or one declared unlike the trait's; both are
  `NotYetSupported` for now.

- GRAMMAR 5.12 names no fault for calling an `unsafe` function outside `unsafe`; typeck reports `NotYetSupported` (proposal:
  `UnsafeCall`).
- The AST printer writes a method of an `impl` block as `P::f(..)` inside the block, which does not parse again (found with
  `unsafe`, not caused by it).

- GRAMMAR names no fault for a wrong number of type arguments, a type argument that cannot be inferred, or a bound that is not met.

Add them here as they come up; each one leaves as an O-decision in GRAMMAR.md (and moves to TODO-DONE.md).

- `testSolang/sol/src/parser/test_parser.sol` ends inside `lexFaultsPassThrough() { assert(..)`: the closing `}` is missing, so the file is a parse fault. Sample files are not edited here; the owner of `testSolang` fixes it.
- GRAMMAR 5.10 lists `err Fn{a b => a}` (missing comma), but `closure_param = pattern [ type ]` makes `a b` a parameter `a` of type `b`, which is legal. The parser takes the typed reading; the `err` example needs another rule (or removal).
- `testSolang/gol/src/api/routes.gol` writes `import ( .. json )`, a bare external crate name. GRAMMAR's `import_path = root ( segment_chain | '.' group )` needs a segment after the root, so the parser reports `invalid import path`. Is `import json` (the crate itself) allowed?
- `testSolang/gol/src/api/routes.gol:30-34`: `Response.json(\n 200,\n json.toString(..).Err{ .. }\n ),` has a newline before `)` without a trailing `,` (the list rule, GRAMMAR 1.2). A sample bug unless the rule has an exception for a last argument that ends in `}`.
- `Fn{weak w, item => ..}` (GOL.md 4): the parser reads `weak` before every captured name (`Fn{weak a, weak b, x => ..}`), because `item` after the comma is a parameter. GOL.md should say whether one `weak` covers a list.
- `PositionalStructPattern` (O146): the checker reports a positional field on a struct pattern (`Wrapper(x) := w`) and `RefutableBinding` for a variant in a `:=`. The parser accepts both already; build it with name resolution of bodies. (review P5)
- `1_` (a trailing `_` on a number) lexes as the number `1` and the name `_`. Is it a fault (`BadNumberSeparator`), or are `1_` and `1_u8` legal? (review T Minor)
- A folder `src/tests` and the folder `tests/` next to `src/` both become the package `[tests]` (collect `package_names`), so a lookup returns whichever package came first. Is `src/tests` legal, or is a `tests` child of the root a `DuplicatePackage` fault? (review, collect Minor)
- The pipeline plan (Resolve and HIR, point 2) says "the AST has no expression ids, so there is no side table", and merges resolve and lowering into one pass because of it. But `ast::Crate` has `ExpressionId`, `StatementId` and `BodyId` arenas, which side tables need. Keep the merge, or keep resolve a separate stage that writes `ExpressionId -> Res`? (review AR8)
- gol is inside the sol parser (a `Language` flag, gol nodes in the shared AST). Does gol desugar into sol's AST, or into HIR, at one boundary? Decide before gol is built, or every stage grows `if language == Gol`. (review AR9)
- GRAMMAR names no fault for the most common type errors: a value of the wrong type (`x int := "a"`, a wrong argument or return type), a condition that is not `bool`, and a call with too many positional arguments. It has `MismatchedOperands` and `MissingArgument` only. Typeck needs the names before it can report them (proposal: `MismatchedTypes`, `UnexpectedArgument`).
- GRAMMAR names no fault for these either, so typeck reports `NotYetSupported`: an argument name that is no parameter, a parameter or field given twice, a `&mut this` method on a value that is not `mut`, an associated function called on a value and a method called on its type (`Point.read(p)`: is that allowed?).
- GRAMMAR 5.7 and 5.38 do not name the fault for a struct literal without `..` that leaves a field out, also one with a default. Typeck reports `MissingArgument`, reading "a struct is built like a call".
- GRAMMAR 7.1 names `UnknownName` / `UnknownItem` for a name that does not resolve. Typeck reports `UnknownItem` for an unknown field or method, and `PrivateItem` (resolve's name) for one it may not see.
- A method written on a plain alias in the alias's own package (`type A := Data`, `A::m`) is collected as a member of `A`, so a second `m` on `Data` is not reported as `DuplicateItem`. Typeck finds it; collect or resolve should attach it to `Data`.
- **A loop body may end in a value, which is dropped** (decided with the user: `testSolang/sol/src/lexer/lexer.sol` writes `for .. { this.bump() }` with `bump` returning a `char`). Built; GRAMMAR 5.5 should say so.
- GRAMMAR 5.4 says an `if` without `else` is `none`: may its block end in a value that is then dropped (`if c { 1 }`)? Typeck wants `none` and reports the wrong-type case above. The same for `break value` in a `for cond` loop.
- GRAMMAR names no fault for a type that names itself (`type A := B`, `type B := A`). Typeck reports `NotYetSupported` until it has a name (proposal: `TypeCycle`).
- GRAMMAR names no fault for assigning to a local that is not `mut` (`x := 1` then `x = 2`). Typeck reports `NotYetSupported` until it has a name (proposal: `AssignToImmutable`). The same goes for `&mut` of a place that is not `mut`.
- GRAMMAR 5.24 says a literal "takes the type the context expects", and a float literal "the expected float type". May an integer literal be a float (`x f64 := 1`)? Typeck reports `NotYetSupported`.
- The parser reports an out-of-range literal as `IntegerOutOfRange`; GRAMMAR 5.24 names it `LiteralOutOfRange` (typeck uses that name). One of the two has to change.
- **An omitted default is evaluated after the written arguments, the omitted ones in declaration order** (decided with the user); struct field defaults under `..` follow the listed fields the same way. Built in MIR; GRAMMAR 5.38 and 5.7 should say so.
- **A struct that holds itself by value (`struct A(next A)`) is `InfiniteSize`** (decided with the user); GRAMMAR should name the fault.
- GRAMMAR names no fault for a type larger than the target can address (`[1000000000000]u8` on 32-bit). Layout reports `NotYetSupported` until then (proposal: `TypeTooLarge`).
- GRAMMAR 3.3 makes `&O` short for `&O..` when `O` is declared `distinct []U`. Is a `distinct` of such a type (`type Name := distinct str`) one too? Layout reports a reference to any `distinct` of a `distinct` as `Unsupported` for now.
- The pipeline plan writes the host function as `write(fd i32, buffer Ptr<u8>, length uint) int`. GRAMMAR 5.21 makes `uint` and `int` there `NotCType`, so step 6 declares it `write(fd CInt, buffer Ptr<u8>, length CSize) CSSize`, which needs casts to and from C types first.
- GRAMMAR 5.21 lists `CLong.(c)` as lossless only into `i64`/`u64` and wider, though "on every target" would also let it into `int` (no target has a `long` wider than a pointer). Typeck follows the table: `LossyCast`.
- GRAMMAR 5.21 says nothing about casts from one C type to another (`CLong.(cInt)`) or between a C type and a float. Typeck reports `NotYetSupported`.
- GRAMMAR 5.21 does not say whether a reference (`&i32`, `&mut Point`) may be in a foreign signature. Typeck reports `NotYetSupported` for it, and `NotFfiSafe` for text and arrays that own memory.
- GRAMMAR 5.15 and 5.33 do not say what an integer `**` with a negative exponent is (`2 ** -1`): a panic, a compile fault when constant, or no operator for a signed exponent? The interpreter does not run it (`NotSupported`), and the MIR checks it as an overflow.
- **Methods of the numbers:** `docs/PRELUDE.md` 4 names them without signatures. Built: `abs(this)` of the signed integers and floats
  (none for the unsigned ones), `min(this, other)` and `max(this, other)`; for floats the one that is not `NaN` wins.
- **`int.MAX` and `int.MIN`** (GRAMMAR 5.33) depend on the target. An associated constant is a literal so far and `std` has no literal for
  them, so `int` has no `MaxValue` or `MinValue`. It needs the constant evaluator, or a way for `std` to ask the width of `int`.
- **`MaxValue` and `MinValue`** are not in `docs/PRELUDE.md`; they are in the prelude, so `u8.MAX` needs no import.
- **Layout** (decided with the user): fields may be reordered, a compiler-chosen enum tag is the smallest that fits, and a primitive is aligned to its size. GRAMMAR 5.31 leaves layout unspecified, so it needs no change unless it wants to promise the tag size.
- **Assignment order** (decided with the user): `place = value` and `place op= value` evaluate the value first, then the place, then write once, so `*bump(&mut y) += y` reads `y` before `bump` runs. Built in MIR; GRAMMAR 4.2 and 5.30 should say so.
- GRAMMAR 5.15 names only `MIN / -1` as a panic. Does `MIN % -1` panic too? The MIR checks it.
- What does `return` inside a parameter default mean, and may a default read `this` (GRAMMAR 5.38 says "parameters declared before it")? Neither is built.
- **Printing a reference.** PRELUDE.md 4 has `println` take a `&str` with no `impl` for it, and GRAMMAR's `type_head` cannot write one
  (`str::impl` only). Built: the compiler gives `&T` the `Display` of `T`, and only that trait. Should it be a rule of the grammar?
- **`println()` alone** (PRELUDE.md 4) needs a default for a parameter typed `impl Display`: `value impl Display = ""` leaves the type
  parameter to be decided by the default, which GRAMMAR 5.38 does not say. Not built; `panic.sol` declares `todo` this way.
- **A user's sink.** `Formatter&(sink &mut dyn Sink)` has a private field and no constructor outside `std`, so how does a user format into a
  sink of their own?
- **Formatter and sinks (decided with the user, not yet in GRAMMAR or PRELUDE.md).** One formatting path for strings, files and the console:
  - `pub type FmtError := distinct none` only means "stop"; anyone may construct it. The sink keeps its own real error.
  - `pub trait Sink { write(&mut this, text &str) Res<none, FmtError> }`, `pub struct Formatter&(sink &mut dyn Sink)` (one concrete type), `Display` and `Debug` have `fmt(&this, f &mut Formatter) Res<none, FmtError>`.
  - `toString()` returns `str` and panics when a `fmt` fails. `println` and `eprintln` return nothing and drop errors.
  - File writes are buffered; `close(this) Res<none, IoError>` flushes and reports. Dropping a written file without `close` does nothing: the write can be lost, and the docs say so.
  - Width and alignment: the value is rendered into a temporary string, then padded.
  - **To change to match:** GRAMMAR 5.13 and 5.14 write `fmt(..) none` (the reflection `Debug` and the override example), PRELUDE.md 1 and 2 give `Formatter.write` and `fmt` as returning `none`, and the `Display` impls of `testSolang` omit the return type.
  - **Open:** how a `distinct none` value is written (`FmtError.()`, the default cast, is assumed).
