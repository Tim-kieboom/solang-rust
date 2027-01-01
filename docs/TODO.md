# TODO

What is left to build and decide for sol (and later gol). When an item is done, **move it to [TODO-DONE.md](TODO-DONE.md)**
with the date and the commit; do not tick it here. The full plan for each slice is in `docs/compiler-pipeline-plan.md`
(gitignored, local only); the language is `GRAMMAR.md`, gol is `GOL.md`, the prelude `docs/PRELUDE.md`.

**The core (GRAMMAR sections 1 to 9) is frozen for v0.** Change it only when the implementation finds a real problem,
and record the change as the next O-decision (O143 onwards).

## Implementation: sol, slice by slice

Each slice ends with a running program and tests. The parser grows when a slice needs new syntax, failing tests first.

### Slice 1: fizzbuzz
- [ ] **Lowering, what is left** (every package item and every function declared inside a body is lowered, see
  `crates/sol_hir/lowering`): `invariant` and `law` (GRAMMAR 10, proposals: they report `NotYetLowered`). Typeck has no enums, so the
  member types of an enum are lowered and no further.
- [ ] **`std` stubs, what is left:** the prelude names types, traits and functions only, with placeholder bodies; container and text methods (`Map.insert`, `str.len`, ..) come when typeck needs them. `Dir`, `IoFault` (GRAMMAR 11), `Gen`, `Arbitrary` (GRAMMAR 12) and gol's `Sync<T>` and `Sol` are left out.
- [ ] Typeck for non-generic code: builtin operators, literal defaults; `UntypedGenerator` and `UntypedEmptyArray` (GRAMMAR 5.7, nothing reports them yet). Crates `crates/sol_thir/{thir,typeck}`; `std` signatures are read on demand and its bodies are not checked; fizzbuzz uses a condition loop (`for i <= 100`) until traits exist. One commit per step:
  1. the type model, the type of each item, a minimal THIR and its printer (built: `typeck::check_crate`; structs, functions, methods, aliases and constants with a written type, everything else is `NotYetSupported`)
  2. literals, locals, operators, `int`/`f64` defaults (`MismatchedOperands`, `LiteralOutOfRange`) (built for function bodies and constants; `int` and `uint` follow the target since layout step 1; default values are checked since step 5)
  3. calls, returns, struct literals, fields, methods (`UntypedReceiver`) (built; `UntypedReceiver` has no case yet, since every value that exists so far has a type once its numbers are defaulted: it comes with closures and generics. Not built: default values are still not checked, calls of closures and of function values, type arguments, `&value`, the `&mut` to `&` coercion, constants used by name)
  4. `if`, loops, `break` values, `never`, `match` on literals (built, with `NonExhaustiveMatch` and `MutBindingInRefMode`. Not built: variant, tuple and struct patterns, `is`, `for .. in`, labelled blocks, the `UnreachableArm` warning)
  5. `NotYetSupported` for the rest, run by the `Compiler`, tried on `testSolang/compiler` (built: the `Compiler` runs typeck for every crate but `std`, default values are typed, and the tester writes `visualize/thir.solc`)

  Left of this item: `UntypedReceiver`, `UntypedGenerator` and `UntypedEmptyArray` (no case reaches them yet).
- [ ] **THIR to MIR, what is left** (`crates/sol_mir/builder`; each comes with what first needs it): a guard on an or-pattern whose name is
  moved, not copied; a field default of another crate's struct whose type names a type parameter. Typeck does not match a literal against a
  field that is a reference (`.Said("hi")` on a `&str` payload, `NotYetSupported`).
- [ ] **Layout, what is left** (`crates/sol_mir/layout`, each comes with what first needs it): enum tags and payloads, niches, `#[repr(..)]`, generic types. `#[repr("C")]` keeps the written order of fields; a primitive is aligned to its size, on 32-bit too, and LLVM has to agree (slice 5). For enums, when typeck types them (decided with the user): a tag the compiler chooses is the smallest that fits (none for one variant, `u8` up to 256 variants, `u16` up to 65536, else `u32`), and each variant's fields may use the padding after the tag. With `as T` of an integer the tag is the value, and `#[repr("u8")]` and so on set the size (GRAMMAR 5.31).
- [ ] **The interpreter, what is left** (`crates/sol_mir/interpreter`; each comes with what first needs it). Every item below that is not typed is `NotYetSupported`:
  - `extern "C"`: more host functions than `abs` and `write` (`write` takes the standard output only), calls of `unsafe` ones (with `unsafe` blocks; `write` in `std.io` should then be `unsafe`, GRAMMAR 5.21), `MissingBody` for a bodiless function outside a block;
  - C types (GRAMMAR 5.21, O149): `tryFrom` and `lossy`, `CVoid`, `PtrMut`, `CStr`, `CString`, variadics `..` (O150), `c""` literals (O151, 5.24); `Target` has no operating system, so `CChar`, `CLong` and `CWChar` are those of Linux on x86;
  - pointers and slices: making a `Ptr` of anything but `u8`, the pointer methods, `Ptr<u8>.(&[N]u8)`, the base cast of `distinct` types other than `str`, `len()` of arrays that are not slices;
  - `this` in the default value of a method parameter.

  Printing goes through `Display` since step 11 of slice 2. An integer is written one digit per call with a `match` for the digit, not the `[20]u8` buffer of the pipeline plan, which needs arrays and indexing first.

- [ ] **Code review 2, what is left** (`docs/review.md`): M7, the MIR printer prints a bare name, so two methods called `get` look the
  same, and prints an aggregate positionally, which is not sol (O117): both need names that the MIR does not carry. A test of two user
  crates waits for dependencies between them. L1 is not reachable until a `distinct` slice other than `str` can be made. Not done on
  purpose: stopping a crate after a type fault, which would hide the borrow faults of its other bodies.
- [ ] **`main`, what is left:** `Res.Ok(none)` is `NotYetSupported`, so a `main` ends with `.Ok`.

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
- [ ] **What step 2 left:** `[profile] constFuel` is not read (there is no `Sol.toml` reading). A constant divisor or an overflow in a
  function body is not checked at compile time (`ConstDivideByZero`, GRAMMAR 5.31). A `for .. in` loop, `==` on text and the
  asserts are `NotYetSupported` in `const` code until `std` marks what they call `const`. A constant with parts (a struct) is
  worked out once to check it and again at each use, and `NotStaticData` is not reported.
- [ ] **3. Generic functions and structs without bounds:** the body is checked once against the parameters; arguments written `<..>` or
  inferred (`SpacedGenericArgs` is the parser's). Also `?T` for a parameter, `Sized` by default.
  (Built in typeck, with `?T` read as `T: ?Sized`. Generic bodies and calls are not built into MIR before step 4. Left open: the parser
  reads no `List<int>.make()`, a `?Sized` parameter used by value is not rejected, and default type arguments (`<R = This>`) are not typed.)
- [ ] **4. Monomorphization** (new crate `crates/sol_mir/mono`): from `main`, one concrete program with **one** type table for all crates, since
  an instance of a `std` generic may name a type of the user. Layout and the interpreter read only that. `InstantiationTooDeep` at 128
  (pipeline plan). This also covers calls into another crate that omit a default.
  (Built. A default that is not written out in place is a body of its own, called as `name::default0`. Left open: the limit is fixed at 128 until `Sol.toml` is read, and a default whose type names a type parameter of a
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
  references; `?T` is `Option<T>`; `.Some(x)` and `.None` take the enum from the expected type; `?` returns the same-named `#[pass]` variant; layout, MIR and interpreter. Open: `Enum.VARIANTS` (O172), `Display` of the other enums, which prints the variant name,
  `Tag<E>`, a constant expression as a value (only literals so far), enums `as` an integer and `#[repr]`,
  `shared` and view enums, bounds on the parameters of an enum, names bound in an or-pattern, a
  cast of the payload in `?`, an enum as a `const`.)
- [ ] What is left of `PartialEq` and `Debug`: `Debug` of `&mut T` (O163); `Hash` of `[N]T`, `[]T` and `&T` where a bound asks for it; `Debug` of `char` and the floats; `[]T`; bounds written in a
  type head (`Option<T: PartialEq>::`); the MIR builder drops a body of `std` that it cannot lower without a word,
  which shows as `NoBody` when it runs.
- [ ] What is left of variant blocks (GRAMMAR 5.8): a chain or `->` on a variant with several fields (needs tuples); `->` through
  a reference when another variant has a payload; a scrutinee whose type is only known later; `str.` as the function of a block;
  `it` in the block of a variant without payload (`NotYetSupported`); the hint of `UnknownChainVariant` as a fix.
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
  parser and HIR, written in `std.ops` and `std.iter`. Open: `dyn A + B` and marker bounds; a method that names `This` (out of the object, `NotCallableOnDyn`, 5.18); a field initialiser is coerced like an argument
  but has no test, as view structs are not typed.)
- [ ] **11. Printing through `Display`:** `Sink`, `Formatter` (a view struct, typed without borrow checking), `Display` impls for the
  primitives and `&str` in `std`; `println(value impl Display)`, `print` and `eprintln` through a console sink (the host `write` takes
  the error stream too). `printInt` goes. `toString`, `pad` and f-strings stay stubs: they build an owned `str`, which needs a heap.
  (Built: all of the above, the impls being those of the integers, `bool` and `str`; `&T` is `Display` when `T` is; view structs are
  typed; a variant with a `none` payload is written `.Ok`; a struct literal's fields take trait objects. Open: `println()` alone (O167), `Display` of `char` and the floats, and a sink of a user's own, which needs a `Formatter` built outside `std.fmt`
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
- `tryPush` and `reserve`, method blocks on an array type (`[dyn]Fault::impl ..`), a range as an index of a `[]T`, `[]T` as `[&]T`, and an OOM
  test, which would take 64 MiB of pushes.
- `unsafe trait` and `unsafe impl`, `unsafe` casts, and the `&mut` base cast of a `distinct` type that needs `unsafe`.
- Pointers: `add` panics on overflow instead of wrapping; `alignOf`, `isNull`, `null`, `addr`, `offset` and the rest of GRAMMAR 5.31; the
  casts between a pointer and `uint` are typed in `std` only.
- Anchored slices (O152, GRAMMAR 5.31): `sliceIn`, `sliceMutIn` and `sliceStatic`, which need a slice made of a pointer and a length
  in the MIR. `asRefIn`, `asMutIn` and `asStatic` are built (slice 3 step 7).
- `free` and `realloc` over `PtrMut<CVoid>` as GRAMMAR 5.21 writes them, which needs `CVoid`.
- `[]T.[..]`, a loop over a `[N]T` by value, and the array casts that `This.[array T]` declares, which GRAMMAR 2.4 builds
  through iterators (`[dyn]T.[..]` pushes its items instead).

### Slice 3: ownership

One commit per step. Steps 1 to 5 and 8 have their fault names in GRAMMAR; those of 6 and 7 are in GRAMMAR 5.45 (O156).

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
  call of a trait method borrows nothing of `this` for an associated type that an impl gives as `&T` (a fault by O168).)
- [ ] **8. Unwinding:** a panic runs the drops on its way out (GRAMMAR 5.30).
  (Built: every call, check and drop has an unwind path in the MIR, which borrowck elaborates like any other drop; `panic`, `todo`,
  `unreachable` and an index past the end are panics now; a `main` that panics ends the tester with 101; a panic in a `drop` while
  unwinding is `PanicInPanic`. Open: the location of a panic; `catch`, `setHook` and `PanicInfo`; `panic = "abort"`;
  `assert` and its relatives are still `todo()`, so they panic whatever they are given.)

### Limited loops: what is left of O153

`for <head> limit N { } else { }` is built for `for cond` and `for { }` (TODO-DONE.md). Left: a loop over items is not typed yet, so
neither is `it` in its `else`.

### Decided, not built yet
- [ ] O185 (GRAMMAR 9, 5.24, PRELUDE): `CStr` is owned and `&CStr` borrows it as one pointer (its length ends at
  the NUL; `.len()` counts to it), `c".."` is a `&'static CStr`, and `CString` is gone; `VecMap` is `DenseMap`
  (`DenseMapIndex`), `BTreeMap` and `BTreeSet` are `SortedMap` and `SortedSet`; `Display.toString` is `displayStr`, and
  `Fs.readToString` is `readToStr`. Rename them in `std`, the compiler, the tests and the samples.
- [ ] O184 (GRAMMAR 5.14, 5.16, PRELUDE): `AutoCopy` is `AutoClone`, with `Clone` as its supertrait
  (`trait AutoClone: Clone {}`), so `impl AutoClone {}` on a type that is not `Clone` is `BoundNotMet`; the fault
  `DropAutoCopy` is `DropAutoClone` (and its section in `explain.md`). Rename it in `std`, the compiler, the tests and
  the samples; `.copy` does not change.
- [ ] O181 (GRAMMAR 2.3, 5.26): built, but a `[]T` does not reach the methods of `[..]T` yet (nothing reads one, see
  "Closures" step 7).
- [ ] O180 (GRAMMAR 2, 5.8, 5.18, 5.26, PRELUDE). Built: the layer of test files, a field and a method of one name
  (with calls of any expression, `(x.f)()`), defaulted type parameters of functions, the implied `where This: Sized`,
  `UseMapForm`, `unreachable(message)`, and `==` between `str` and `&str`. Not built:
  - `std`: `&str: PartialEq<str>`, the way back of `str: PartialEq<&str>`, and the `debugAssert`s with the same signature as
    `assertEq`, which are `todo()`. `assert` does not say the text of its condition.
  - `TestItemInNormalCode` (GRAMMAR 2.1): naming a test item in normal code is `UnknownItem` so far. A method that a
    test file writes on a type of the package is still seen by the package.
- [ ] O179 (GRAMMAR 1, 5.4, 5.14, 5.15, 5.25):
  - `t.0.1`: the parser splits the FLOAT token into two indexes (a FLOAT with an exponent is no index); `ChainedTupleIndex`
    goes, from the parser and `explain.md` (the commit says why its test changes).
  - `char.(65)`: `LossyCast` as today, with `char.(65u8)` as the suggested fix. `f64.(c)`, `char.(1.5)` and their `tryFrom` and
    `lossy` are `NoCast` (new, with a section in `explain.md`), not `NotYetSupported`.
  - `&T` and `&mut T` implement `PartialEq`, `Eq`, `Hash`, `PartialOrd` and `Ord` by their pointee in `std`; the special case for
    `&T` children of an implicit impl can go.
  - Captures (5.25) and unused `match` values (5.4) need no change beyond what the closures steps and the sample do.
- [ ] O178 (GRAMMAR 11, 5.19): capabilities, one step each, test first. Built so far (TODO-DONE.md): `Fs` with
  `main(sys System)` in both backends with a `System` of `fs` alone, `Fs.readToString` and `Fs.write` on the real files and
  on a test's, `CapabilityAttribute`, and tests that take an `Fs` or a `System`. Left: the other kinds as fields of
  `System`, `Env.var`, `Process.run`, and steps 4 to 6.
  1. `System` in the prelude and `main(sys System)` (with or without `Res`) accepted by `BadMainSignature`; the runtime makes the
     `System` and passes it, in the interpreter and in the LLVM backend.
  2. The capability types of PRELUDE.md 8 (`Fs`, `Env`, `Stdin`, `Process`, `Clock`, `Rng`, `Net`), each one concrete type with a
     private backend, marked `#[capability(kind)]`, with no public constructor, `Default` or base cast; `CapabilityAttribute` outside `std`.
  3. `std.env.args()` (ambient) and the methods the compiler in sol needs first: `Fs.readToString`, `Fs.write`, `Env.var`,
     `Process.run`; host functions in the interpreter, libc in the backend. Then the rest of PRELUDE.md 8.
  4. `System.ambient()` with `[capabilities] self = ["ambient"]` in `Sol.toml` (PROJECT.md), `MissingGrant` without it.
  5. Test backends and `TestControl` (in-memory `Fs`, a clock that moves when told, a seeded `Rng`, `Stdin` and `Env` set by the test),
     `#[real(..)]` and `NoTestBackend`: with `sol test`.
  6. Later, in the tools: what each function can reach (`sol doc`, hover, `sol check --json`, 11.3).
- [ ] O177 (GRAMMAR 1): `implies` is a reserved keyword like `async`; a test that `implies` as a name is `ReservedKeyword`.
  Sections 10 and 12 are put off until the compiler in sol runs, so nothing of them is built further; what the parser
  already reads of them stays.
- [ ] O176 (GRAMMAR 1.2): a line that starts with `<` starts a new statement or item, so `continues_line` in
  `parser/src/expression/mod.rs` leaves out `<`, and the test `every_binary_only_operator_may_start_a_continuation_line` in
  `tests/continuation.rs` drops `"<"` (the commit names O176 as the reason). `<=` still continues.
- [ ] O175 (GRAMMAR, review of the whole grammar): an unsafe impl is written `Type::impl unsafe Trait`; one-line `extern "C" ( .. )`
  blocks with `,`; the default cast `This.()` in `cast_def`; generics and `where` on methods in a block; a closure never coerces to an
  `extern "C" Fn` (`NotFfiSafe`); variadic promotions suggest `CInt.(x)`. Check each against the parser and typeck when its area is next touched.
- [ ] `tryFrom` and `lossy` between a float and a C type: `NotYetSupported` (see the design questions).
- [ ] What is left of O161 (GRAMMAR 2.10, 5.15): casts of generic `distinct` types; array casts (`This.[array T]`);
  `pub This.()` for `FmtError` in `std`.
- [ ] What is left of owned text and `[]T` (GRAMMAR 3.3, 5.15): `len()`, indexing and `&[..]T` of a `[]T`; `.copy` on a
  `&str`; `pad`; a loop over the characters of a `&str`.
- [ ] What is left of f-strings (GRAMMAR 5, format specs): every spec but `?` (width, fill, precision, `x`, `#?` ..), `fstr".."`, and
  `Display` of `char`, the floats and enums, which the samples put into `{}`.
- [ ] In a `Display` impl, `f.write(&make())` is `BorrowOutlivesValue` ("what is behind `f` is used after the function ends"): the
  borrow of the text is taken for one that the `Formatter&` keeps. The same call on a plain struct passes.
- [ ] O157: `#[operator("-")]` on `Neg.neg`; an alias of a type that borrows needs its `&`; an integer `**` with a negative exponent panics
  in the interpreter (it is `NotSupported` there)
- [ ] `Debug` and `PartialEq` of `std` types that lack them (`str`, `char`, the floats, arrays): `assertEq` on one is `BoundNotMet` until then
- [ ] **O163, formatting** (GRAMMAR 5.1): `Formatter.(&mut sink)` as a public cast instead of `Formatter.make`; `Debug` of `&T`, `&mut T`
  (today only `Display`); then `fstr".."` as `FmtArgs&`, and `Sink.writeFmt`. Decided with the user before: `println` and `eprintln` return
  nothing and drop errors; width and alignment render the value into a temporary string, then pad it.
- [ ] **O164, reflection** (5.13): `field.get(value)` instead of the function `get`, in the compiler and in `std` (`cmp.sol`, `fmt.sol`);
  `name()` without type arguments, `fullName()`; `NotConst`; `constPanic` in a branch of a `const` function; `ComputedTypeInSignature`.
- [ ] **O165, `distinct`** (2.10, 3.3): the `unsafe` cast from `&base` to `&T`, `UnsafeCast` (today `NotYetSupported`), `#[noBaseCast]` that
  leaves the declaring package alone, `&Name` of a `distinct` of a `distinct` (layout: `Unsupported`). Then `str.fromUtf8`.
- [ ] **O166, constants** (2.3, 2.5): `const` in a method block; `PatternInConst`; the fault for an `int` constant as a length suggests
  `const N uint := 4`.
- [ ] **O167, calls** (5.26, 5.38): `Point.read(&p)` and `Point.read` as a value; `NotAMethod`; a default that decides the type of an
  `impl Trait` parameter, so that `println()` and `todo()` work; `this` in a default; `JumpInDefault`.
- [ ] **O168, small rules:** `MissingLifetime` for `type Item := &T` in an impl (the test in `associated.rs` that accepts it changes with
  it); `MutBorrowsView` for `&'a mut Pair&['a, 'b]`; `OrPatternMismatch`; `DuplicatePackage`; `import json`; `BadNumberSeparator`;
  references as parameters of C functions; casts between C types and from one to a float; the name `MultipleMain` goes.
- [ ] **O169, `SeparateImports`** (2.1): the warning, once per run of imports, with the merged block as its fix (`sol fix` applies it once
  that exists), and a section in `explain.md`. In the same change the runs in `std` become one block: `cmp/impls.sol`, `fmt/impls.sol`,
  `io.sol`, `mem.sol`, `str.sol`.
- [ ] **O170, style warnings** (4.3, 5.1, 7.1): `RedundantReturn` (not before `.Variant`) and `LongForm`, each with its fix and a section in
  `explain.md`; `RustSpelling` for `type A = B` and `const N: T = e`. In the same change `std` follows them: `fmt.sol` (`return Ok(())`,
  `toString() str => {`) and `fixedArray.sol` (`name: name`), and the sol code in the compiler tests where it is not what is tested.
- [ ] **O171, provided impls** (2.9, 5.26): `impl` as a trait item in the parser, AST, printer and HIR; in typeck the impl for each type that
  implements the outer trait, the order of 5.26, the supertrait it implies, the orphan rule at the type's impl, `TraitCycle`. A fault in one
  names both traits. Then `std.num` (which has `Overflowing<T>` and `OverflowingAdd`, `Sub` and `Mul`, with `checked`, `wrapping` and
  `saturating` as their default methods) turns those defaults into the provided `CheckedAdd`, `WrappingAdd` and `SaturatingAdd` and the
  same for `Sub` and `Mul`, adds `R = This`, and gives each integer an own `Wrapping` impl. Left of the integers meanwhile: `u128` and
  `i128`, and the methods for `neg`, `shl`, `shr` and `pow` (GRAMMAR 5.15). Tests: the `u8` example of 2.9.
- [ ] **O172** (2.7, 5.1, 5.21): `E.VARIANTS` and `Tag<E>.VARIANTS` as a `&'static [..]E` (a test in `enums.rs` expects a fault today); `tryFrom` and
  `lossy` between floats and C types; `Debug` of `str` and `char` writes the other control characters and the bidirectional ones as `\u{..}`.
- [ ] **`std` methods left out** (docs/PRELUDE.md 4): `f32.parse`, `bool.parse`, `char.parse`, and `isAlpha` of more than ASCII.
- [ ] **What is left of `.copy`** (GRAMMAR 5.6 rule 8): `[]T` from `&[..]T`, a `*T`, and a `[N]T` of elements that are not
  `AutoCopy` are `NotYetSupported`. A generic `T: Clone` that stands for one of them compiles and panics when it is copied.
  Closures are not tested.
- [ ] **`Map`** is a hash map with `K: Hash + Eq` (O49). Left of it: `iter`, `keys`, `values`, `[k]`, `for` over one other
  than by key and value, a set, and the seed: `SOL_HASH_SEED` is not read, so the hashes are the same in every run and
  keys can be made to collide on purpose.
- [ ] **What is left of tuples** (GRAMMAR 5.7): named tuples (`(id: 1, name:)`, their type and patterns), a compile-time `t[i]`, and a `(..)` pattern inside a variant's payload in a `:=` declaration.
- [ ] **What is left of generic traits:** a call on a type does not choose between two impls of one trait by its argument
  (`x.like(true)` with `Like<int>` and `Like<bool>` takes the first), only a call through a bound does; an associated type
  of a generic trait is not told apart by the arguments; there is no `dyn` of one.
- [ ] **What is left of `sol test`** (PROJECT.md 7): it runs every test in the interpreter, one after the other. No
  `#[timeout]`, filters, `--list` or parallel runs; a test with parameters is not refused.
- [ ] **What is left of const generics** (GRAMMAR 3): `N` as a value (`NotYetSupported`), parameters of structs and enums,
  explicit arguments (`f<4>()`), a length computed from `N` (`[N * 2]T`), and `const N` of a type other than `uint` is
  not rejected.
- [ ] **The borrow checker tells the lifetimes of a type apart only for a `This`:** what a function that returns `This`
  puts into each lifetime, what a whole local moved from it keeps, and what a method gets back from `this`. A result or a
  `this` that is written otherwise (`Two&['a, 'b]`), and a value that something was written into, borrow all by each.
- [ ] **What is left of limited types** (GRAMMAR 2.10): `match` on one, its `Debug`, `Clone`, `Hash` and the other traits of
  the base, the niches, `#[noBaseCast]`, bounds that are not a literal or the name of a constant, and `u128` bounds above
  `i128::MAX`.
- [ ] **What is left of format specs** (GRAMMAR 5.1): `x X o b e E` and `#` (`NotYetSupported`), `UnsupportedFormat` for a
  spec the type does not support, `padNumber` for a `fmt` of one's own being untested, and a float without a precision,
  which still writes its whole part only.
- [ ] **`std.env` and `mem.new` are `todo()`**, so the calc sample builds and panics at once.
- [ ] **Methods of a block whose head names lifetimes** (`Pair&['a, 'b]::{ .. }`, apart from the declaration) are
  `UnknownItem` at a call.
- [ ] **Nothing is moved out of a `*T`,** also where the box is owned and could be taken apart; `*p` on one is
  `NotYetSupported`.
- [ ] **A `*dyn T` and a `*[]T` are not freed:** `new` builds only the box of a value with a size; the two words of the
  others are left as they are when dropped.
- [ ] **The interpreter gives a program no arguments:** `std.env.args()` is empty there, and `sol run --interpret` refuses
  them. `std.env.var` and `currentDir` are still `todo()`.
- [ ] **The range of a `for` loop with an index counts `int`** when nothing before the loop says otherwise: the body cannot
  make `x` of `for i, x in 0..3` another integer, as it can without `i`.
- [ ] **The bounds of an impl are not checked** where a type is asked for a trait: `[dyn]S` and `[2]S` pass `T: Debug` when
  `S` has no `Debug`, because `impl Debug where T: Debug` matches by its head alone.
- [ ] **Bounds in a type head** (`VecMap<I: VecMapIndex, T>::`) do not parse; `::where` does.
- [ ] **Slices in `std.collections`** are read and made as a struct of the pointer and the length (`SliceParts` in `slices.sol`), which
  relies on the order of the two. `sliceOf` and `sliceOfMut` there become the `sliceIn` and `sliceMutIn` of O152.
- [ ] **`Utf8.text` in `std.str`** reads a `&str` from a struct of its pointer and length, which relies on the order of the two. Build it
  with `str.fromUtf8` or the cast of O165, whichever comes first.
- [ ] **`Number`, `AnyInteger`, `SignedInteger`, `UnsignedInteger` and `Float` in `std.num`**, so that a type like `Vec2<T: Number>` can have
  fields of any number. Ordinary traits, written by hand, that a user's own type (`Fixed`, `Meters`) can implement too. The primitives get them in `num/impls.sol`.
  The contents are a proposal, to be settled when they are built:
  - `Number`: `AutoCopy`, `PartialOrd`, `Add`, `Sub`, `Mul`, `Div`, `Rem` with `Output = This`, and the constants `ZERO` and `ONE`;
    `lossyToF64(this) f64` and `T.lossyFromF64(x f64) This`, which do what `f64.lossy(n)` and `T.lossy(x)` do (GRAMMAR 5.15: a float to an
    integer saturates, `NaN` is 0). The name says `lossy` as O162 asks: an `i64`, `u64` or wider above 2^53 does not fit in an `f64`. The
    restriction `noLossyCast` (12.3) has to count them too
  - `AnyInteger: Number + Ord + Hash`, signed or unsigned, as the name says: `MaxValue`, `MinValue`, the bit operators and shifts, and the `Overflowing` traits (O171)
  - `SignedInteger: AnyInteger`: `Neg` with `Output = This`, `abs`, and `unsignedAbs(this) This.Unsigned` with `type Unsigned: UnsignedInteger`
    (`u8` for `i8`), which never overflows
  - `UnsignedInteger: AnyInteger`: adds nothing, only says that there is no value below `ZERO`
  - `Float: Number`: `Neg` with `Output = This`, `abs`, `sqrt`, `floor`, `ceil`, `NAN`, `INF`

  Needs first: `Add<Output = This>` as a bound and a bound on an associated type (slice 2, steps 6 and 7), bounds on a struct,
  and `sqrt`, `floor` and `ceil` themselves. When it is built, `docs/PRELUDE.md` 4 lists them. Rejected: a trait made from a list of types (`trait Number as [f32, u8, ..]`), because no other type
  could join, and what `T: Number` can do would follow from the impls of 14 types instead of being written down.
- [ ] **What is left of `for .. in`** (5.5, 5.9): `IntoIterator`, so that `Map` and a type of the user's are looped over without being
  an `Iterator` (needs generic traits and `impl Trait` as a return type; a `for` takes an `Iterator` or a `[dyn]T` until then);
  `[]T`, and `[N]T` by value; `for i, el` (needs tuples); a limit on a loop over items; ranges without both ends, and of `char`. When
  `.copy` is built, `ArrayItemsMut` of `std.collections` must not be `Clone`: two of them would give the same `&mut` out.
- [ ] **`for .. in` over a range is built:** rewrite the counter loops of `std` (`mut index := 0`, `for index < length`, `index += 1`; in
  `cmp/impls.sol`, `io.sol`, `str.sol`), because agents copy them. Then decide whether such a loop gets a warning.
- [ ] **`const` code calls `const` functions only** (GRAMMAR 5.29): another call is `NotYetSupported` and should be
  `NotConst`. Left of `for` in `const` code: two names (`for i, x in`), and a loop over a `[dyn]T` by value, a `Map` or
  `str.chars()`.
- [ ] A method called straight on a constant of a type, `u8.MAX.wrappingAdd(1)`, is `NotYetSupported` ("this call"): the
  constant goes in a local first.
- [ ] A second `m` on `Data` written as `A::m` with `type A := Data` is found by typeck only: collect or resolve attaches it to `Data` (O148).
- [ ] The AST printer writes a method of an `impl` block as `P::f(..)` inside the block, which does not parse again.

### Clearer faults (before slice 4)

The goal: a fault says as much as Rust's. Steps 1 to 3 come before slice 4, so that its many new faults are written in the new form once;
It can go alongside other work. One commit per step. Steps 1 to 7 are built (TODO-DONE.md).

What a fault should look like (the layout is an example, the content is what counts):

```
Error[MismatchedTypes] at src/main.sol:8:15 - 19:
expected `int`, found `bool`
  2.│ 
  3.│ scale(p &Point, by int) int => p.x * by
    │                 ------ the parameter `by` is `int`
  4.│ 
  7.│ main() {
  8.│     scale(&p, true)
    │               ^^^^ this is `bool`
  9.│ }
    └──────────────────────────────────────────

Error[BorrowConflict] at src/main.sol:4:5 - 15:
`xs` is changed while it is borrowed
  2.│ main() {
  3.│     first := &xs[0]
    │              ------ borrowed here
  4.│     xs.push(2)
    │     ^^^^^^^^^^ changed here
  5.│     println(*first)
    │             ------ the borrow is used later here
  6.│ }
    └────────────────────
```

- [ ] **Found while writing the explanations** (`crates/compiler/src/explain.md`):
  - Declared by the parser and reported by nothing: the names in `NOT_RAISED` of `compiler/src/tests/fault_explain.rs`.
    Raise each where it belongs or remove it. `struct V&['a, 'a]` compiles without `DuplicateLifetime`.
  - Still two faults for one mistake: a closure or a stacked `impl` with a
    fault inside a body can add `ExpectedItem`.
  - An `import` of a private item gives `PrivateItem` twice at the same place (from resolve and from lowering).
- [ ] **`LossyCast` says what to write instead** (GRAMMAR 5.15, 5.24, 5.33). It names the two types but offers no fix:
  - an integer literal cast to a float (`f32.(1)`, `f32.(1int)`): the float literal, `1.0f32`, when the float holds the value exactly;
    a note says that an integer literal is never a float;
  - any other integer cast to a float (`f32.(n)`): `f32.lossy(n)`, which rounds to nearest. Offer it only once `T.lossy(x)` of floats is
    built, and `tryFrom` below only once that is ("Decided, not built yet");
  - a narrowing between integers (`u8.(n)`): `u8.tryFrom(n)`, which gives a `?u8`, or `u8.lossy(n)`, which keeps the low bits.
  The `lossy` and `tryFrom` fixes are suggested, not safe: they change the meaning or the type.
- [ ] **Three typeck faults that say too little** (`sol_thir/typeck/src/fault.rs`):
  - `CannotDerive` always says "`T` cannot be `AutoCopy`" (the trait is fixed in its `#[error]`), also when `implicit.rs:285` reports it
    for another implicit trait. Seen in `testSolang/sol/src/lexer/token.sol`: "`Token` cannot be `AutoCopy`: its part of type `f64` is not",
    where the trait at fault is `Debug`. Give the kind the trait's name and say it: "`Token` cannot be `Debug`: its part of type `f64`
    is not". A label on the part, and a note on the attribute that skips it.
  - `TraitItemMismatch` says only "`name` is declared unlike in its trait". Show both signatures, the trait's as a labelled place on its
    declaration and the impl's on the method, and say what differs (a parameter's type, `this` against `&this`, the return type, `const`).
  - `MissingLifetime` says only "a lifetime is left out that nothing decides". Say which reference has no lifetime and why elision
    cannot decide it (more than one reference among the parameters and no `this`), mark the parameters it could come from, and offer
    the fix with a named lifetime written in.

### Slice 4: compile time

How it works is in the pipeline plan (the DECIDED points on templates, inference and `const` expansion); what the language says is
GRAMMAR 2.5, 5.13, 5.14 and 5.29. One commit per step, each usable on its own. Today a `const` in a body works, a package constant
and an array length may be any `const` expression, and `const if` does not parse.

- What step 3 left: const generics (`<const N uint>`) are built for impls and functions only (below); `[_]T` in a
  signature and array literals are not built, so no fixed array can be made yet; a type whose length needs the size of
  that type (`struct S(a [sizeOf<S>()]u8)`) is said as `NotYetSupported`, not `ConstCycle`; the type-checked crate is
  typed again for every round of lengths that need each other.
- What step 4 left: a constant that depends on `This` (a default of a trait, one of a generic impl) is not checked when
  it is compiled, only when it runs; `ZeroLimit` is for a name of a constant, not for `N - N` or `T.N`; a method block
  takes no constants yet (O166); `int.MAX` and `int.MIN` of `std` are worked out at every use.
- What step 5 left: a `const for` goes over a range only, of at most 1024 rounds, and there is no `const for` in the
  arms of a `match`; a `const match` has no guard and matches numbers, `bool`, `char` and text only; a `const { }` takes
  its type from what is in it, not from what is expected of it (`x u8 := const { 5 }` is `MismatchedTypes`); a crate
  is typed again for every level of values that need each other.
- What step 5b left: a template is checked when `main` reaches it, so a library or a program with other faults does not
  check it; a template that is run at compile time (by a constant, an array length or a `const` statement) is
  `NotYetSupported`; an instance borrows by the signature of the template; `ComputedTypeInSignature` comes with computed types (6b); each new level of instances types
  and builds the crate again.
- [ ] **6c. What reflection still lacks:** computed types (`tupleOf`, `namedTupleOf`, `optionOf`, `arrayOf`, `sliceOf`, `refOf`)
  and a `const` binding used as a type, `construct`, `fieldNames`/`variantNames` (tuples and array literals come first);
  `attrs`, payloads and values of variants; `const for` in the arms of a `match`; `List<int>.type`; `ComputedTypeInSignature`;
  handles, so that an info can be passed to a `const` function (pipeline plan).
- What step 6b left: `field.ty` stands for a type as a type argument of a call, not inside another type (`[]field.ty`) or in
  a declaration; `const match` on a type has no guard and binds the whole info.
- [ ] **7b. What implicit traits still lack (5.14):** `Debug` of a `distinct` type (see the design questions), `partialCmp` of an
  enum (an empty `impl PartialOrd {}` of one is `ConstPanic`); the text of `#[debug(expr)]` and `#[skip(..)]` in generated bodies (needs `attrs` in reflection; a type that has
  them has no implicit impl of that trait); `#[default]` and `Type.()` for skipped fields; `Clone` of `?T` and `Res` payloads
  that are not written fields; `Debug` of `str`, `char` and the floats; `ImplicitNeedsDefaults`; the chain to the cause in the
  fault of a missing trait; `#![implicit(none)]` in the root file only (today any file); a blanket impl loses to the implicit
  one (5.26).

- What slice 5 left in the LLVM backend: 64-bit x86 only; no location in a panic message and no `panic = "abort"`; a
  float cast to an integer, a dereference of a slice and a reference to one are not compiled; what a test leaves
  allocated is only checked on the interpreter.
- [ ] With the first fixed array that can be made: the buffer of `print` and `println` is a `[256]u8`, not the struct `Room` of
  `std.io`.
- [ ] With the first type that has interior mutability (`Cell`, `Atomic`, `Mutex`, ..): a `&` to a value that holds one is not
  `readonly` and `noalias` for LLVM (`crates/sol_mir/llvm/src/attributes.rs`), which every `&` parameter is today.

### The `sol` command

The steps of v0 are built ([TODO-DONE.md](TODO-DONE.md)). What the command does is in [PROJECT.md](PROJECT.md) 1 and 2.

### Closures and iterator adaptors (GRAMMAR 3.2, 5.10, 5.25, 5.27)

Both v0 samples need them. Parser, AST, HIR and lowering have closures and their captures already; typeck reports
`a closure` and `a function type`.

**Model.** Each closure has a type of its own, a struct of what it captures, and its body is a function that takes that struct
first (`&`, `&mut` or by value: `Fn`, `FnMut`, `FnOnce`). A capture by reference is a field of a reference type, so layout,
borrowck, drops, the interpreter and LLVM treat it as any struct. Typeck types the body with the function around it and decides
how each name is captured, since the field types depend on it. `Fn(A) R` is a bound on a type parameter, also as `impl Fn(A) R`.

One commit per step, each test-first and ending with a program that runs or is rejected by its fault.

- [ ] **1. Without captures:** `F: Fn(int) int` and `impl Fn(int) int`, parameter types from the expected signature or written
  (`UntypedReceiver`), `it`, pattern parameters, `return` in a closure, `x := Fn{a int => a + 1}` and `x(2)`, monomorphization.
  Built, except:
  - pattern parameters: typeck does not destructure a struct or tuple anywhere yet (`this pattern`);
  - `UntypedReceiver`: typeck reports it nowhere; a parameter nothing gives a type is `CannotInfer`;
  - `x := Fn{it + 1}`, whose parameter is typed by the literal beside it, is `CannotInfer`;
  - a closure in a generic body that is wanted for one type (a template) is `NotYetSupported`;
  - a `Fn` bound on a struct or an enum is not held to.
- [ ] **2. Reading captures:** borrowed, also an `AutoCopy` value (5.25, as in Rust); a closure in a closure; what a closure
  borrows stays borrowed while it lives (`BorrowConflict`, `BorrowOutlivesValue`). Built, except:
  - `this` inside a closure of a method is `NotYetSupported`.
- [ ] **3. `FnMut`, `FnOnce` and `move`:** assigned and moved captures, drops of what a closure owns, `CalledTwice`,
  `UseAfterMove` at the closure. Built, as Rust does it: a closure that changes a variable is `mut` to be called, and
  one that moves a field out of a variable takes the whole variable.
- [ ] **4. A function as a value** where `Fn(..)` is wanted: a function name, a method (`Point.read`), a cast (`T.`).
  Built, except:
  - a built-in, `unsafe` or foreign function, and one used in a template, are `NotYetSupported`;
  - a generic function or a cast whose types nothing asks for is `CannotInfer`;
  - of the casts, those a type declares and those between numbers and to `char` (`str.` of text, `int.` with no argument
    are `NotYetSupported`);
  - a path that a variant block applies (`.Err{panic}`, 5.8) is not one of this step and is not built.
- [ ] **5. Adaptors on `Iterator`:** `map`, `filter`, `any`, `all`, `fold`, `position`, `sum`, `collect`, `join`. Needs generic
  methods with a default body in a trait, which typeck does not have (slice 2 step 5): try that first.
  Built: `map`, `filter`, `any`, `all`, `fold`, `position` and `count` (generic default methods work, and an `Fn(..)`
  bound may name `This.Item` or stand on an impl's parameter; what a closure gives is borrowed from what it holds and
  is given).
  `collect`, `join` and `sum` are built in typeck: they gather the items first, so they allocate, and are no
  methods a generic bound could reach. Not built: `collect` into a type with an array cast of its own.
- [ ] **6. Slices and arrays:** `sortBy`, `partitionPoint`, `windows`, `contains`, as the samples call them.
  Built on every slice (O181), with `sort` (`T: Ord`, which the integers and `char` implement), `get`, `first` and
  `last`.
- [ ] **7. Generators:** `[dyn]T.[for x in xs => ..]`, a closure of kind `Generator`.
  Built for `[dyn]T` and `[]T`, with `for i, x`, the short form `[for xs]` and an integer as the source (also in a
  `for` loop). Not built: an array cast a type declares itself, which needs `impl IntoIterator<T>` in typeck, and
  reading a `[]T` (`len`, index, loop).

Not in these steps: async closures, `weak` (gol), a closure as `dyn Fn` or as `extern "C" Fn`, a closure returned as
`impl Fn` (needs `impl Trait` as a return type).

### Benchmarks

Two kinds: how fast the compiler is (a tool of this repository, needed now: review 3, B6, Y6, N3 and N4, make the tests take
7.5 minutes), and how fast what it builds runs (`sol bench`, GRAMMAR 5.1, later). The per-stage `Timings` of the `Compiler`,
which the tester prints, are the start. Times depend on the machine, so no test fails on a time; tests guard what can be
counted, and times are compared on one machine, before and after a change.

- [ ] **4. Programs that run:** `cargo run --release -p bench -- run`, with `--features llvm` for the executables. A few
  programs from the corpus that use only what is built today:
  - recursive `fib`;
  - a sieve over a `[dyn]bool`;
  - n-body (floats and structs);
  - a loop of method calls on structs;
  - `dyn` trait calls;
  - text written in a loop.

  Each runs on the interpreter (steps and steps per second), as an executable at `-O0` and at `Optimization::Full`, and,
  where there is one in `bench/c/`, as the same program in C built with `cc -O2`. The ratio to C does not depend on the
  machine, so it is the number to watch.
- [ ] **5. A record:** `docs/benchmarks.md`, a table per milestone (date, commit, machine) of the totals of 3 and the
  ratios of 4. Written by hand from `--save`, not by CI.
- [ ] **6. Black box, for the compiler in sol:** the harness also runs a `sol` binary given by path (`sol check` and
  `sol build` over the corpus, wall time and peak memory only), so that stage 2 is compared with the Rust compiler on the
  same files ("After v0"). The corpus moves with the samples at the split.
- [ ] **7. `sol bench` (later, after closures, the `Clock` capability and `std.test`):** `bench_*.sol` files with
  `#[bench] name(b &mut Bencher)` and `b.iter(Fn{=> ..})` (GRAMMAR 5.1), `Bencher` in `std.test` (PRELUDE 8), run by
  `sol bench` (PROJECT.md "Later"). Then the programs of 4 become bench files, and the harness calls `sol bench` for them.
  What `sol bench` prints and its flags are for PROJECT.md (design session).

Order: 1 and 2 first, since they guard the fixes of B6, Y6, N3 and N4; then 3; 4 and 5 when the backend is next worked on;
6 with the bootstrap. None of it is on the freeze checklist; the counters of 1 are part of the fixes they guard.

### Later
- [ ] Iterators beyond the adaptors above (closures are planned above)
- [ ] Async: `task`, `spawn`, `spawn.parallel`, async closures
- [ ] Concurrency, FFI, `unsafe`
- [ ] Patterns (`is`, slice patterns), type aliases
- [ ] Rust-spelling faults and fixes (O142): the two tables, `sol fix`, `sol fix --suggested`, `sol check --json`
- [ ] `Sol.toml` driven multi-crate builds

### Lang items: what is left

- [ ] `MissingLangItem(kind)`, raised when lowering or typeck first asks for an item that is not marked (pipeline plan, O143). With
  the embedded `std` none can be missing, which a test checks; it is needed once `std` can be swapped (`SOL_PRELUDE_PATH`).

## Finish line for v0

Both samples are there (TODO-DONE.md): the calc sample and `tally` build and their tests pass in the interpreter.

## After v0: the compiler in sol

The compiler is to be written again in sol, so it has to run on Windows too. The order: the decisions first, then the samples,
then the language and `std` the compiler's own code needs, then the backend and Windows, then the freeze, the split and the
rewrite (pipeline plan, "Backends, the toolchain and the bootstrap").

**Decisions (design session), before what they block:**
- [ ] The design questions below ("Design questions found while implementing").

**The language and `std` (implementation), each with what first needs it:**
- [ ] Closures and captures, iterators and their adapters (`map`, `filter`, `collect`, ..), `for .. in` over any `IntoIterator`:
  the largest piece (see "Closures and iterator adaptors").
- [ ] Owned text: `StringBuilder`, `toString`, f-strings, which need a heap `str`.
- [ ] A set, and the seed of `Map`.
- [ ] `std.fs`, `std.env`, `std.io` and `std.process` as capabilities (O178, see "Decided, not built yet").
- [ ] The test backends of O178 (`TestControl`, `NoTestBackend`, `#[real(..)]`), with `sol test`.
- [ ] Interior mutability (`Cell`, `RefCell`), for interners and caches (and the `noalias` item of slice 5).
- [ ] The rest of `sol test` (PROJECT.md 7), so that the compiler in sol has its tests.
- [ ] `#[if(test)]` on an item and `#![if(test)]` on a file (GRAMMAR 5.11, 2): a normal build drops them, so normal code
  that names one is `UnknownItem`. Today the parser reads the attribute and nothing acts on it, so `main` can call
  `LinkedArray.emptySpaceStack` (`std.collections`, `#[if(test)]`). Only test file names (`test_*.sol`, `tests/`) work.

**The backend:**
- [ ] What slice 5 left: a float cast to an integer, a dereference of a slice and a reference to one.
- [ ] A Windows target for the LLVM backend: an operating system in `Target` (the sizes of `CLong`, `CWChar` and `CChar`),
  `write` of the Windows C runtime (32-bit lengths) for panic messages and `std`, linking with the bundled `lld` and MinGW
  sysroot (which also cross-compiles from Linux), and the Unix-only exit status in the tests.
- [ ] Text IR through the bundled toolchain (pipeline plan, "Backends, the toolchain and the bootstrap"), one step each:
  1. The Rust compiler prints its inkwell module and hands the text to `clang` instead of writing the object file itself; the
     tests and the tester's `llvm.ll` stay as they are.
  2. Determinism: no output in the order of a `HashMap`; a test that builds the same crate with two hash seeds and compares the IR.
  3. The bundled toolchain (PROJECT.md 6): a pinned `clang` and `lld`, a MinGW sysroot, `SOL_TOOLCHAIN`, `MissingToolchain` and
     `ToolchainMismatch`; `CC` and `cc` go.
  4. In sol: `SOL_HASH_SEED` read by the `std` runtime, and the same determinism test for the compiler in sol.
  5. The bootstrap check: stage 2 and stage 3 give identical IR, and the Rust compiler and stage 2 equal canonical IR
     (`llvm-as`, `llvm-dis`) on the test crates.
  6. Later: the LLVM C API through the real FFI, in place of text.

**The freeze and the split:**
- [ ] The freeze checklist: every item of "The language and `std`" and "The backend" above (step 6 of text IR excepted), the
  runtime of O178 in the Rust compiler included. When it is built, the Rust compiler gets bug fixes only. A gap the port finds
  unfreezes that one feature; the user decides, and it is written here first.
- [ ] The split: the language documents (GRAMMAR, PRELUDE, PROJECT, GOL), `std` and the samples move to a new sol repository;
  this one becomes `solang-rust` and refers to them at a pinned commit. A CI job in the sol repository builds `std` and the
  samples with the pinned `solang-rust` on every commit.
- [ ] The handover: stage 2 and stage 3 agree, the Rust compiler retires, releases of `sol` per platform, and a CI job that runs
  the chain from `solang-rust` through every version.

## Parked, and until when

- [ ] **serde (SERDE.md, O183):** a crate `serde` of its own, outside `std`; parked until the compiler in sol has dependencies, then
  its open questions (SERDE 7: visitor widths, `Unexpected`, borrowing, `#[tag]` and `#[flatten]`) are decided with the reflection of
  5.13 it relies on. SERDE.md moves to the sol repository with the other documents.
- [ ] **Contracts (GRAMMAR 10) and strictness levels (12):** put off until the compiler in sol runs (O177), then decided with it as
  the first large program to try them on; prune them then (the simplicity score). Their sample is the hidden
  `testSolang/.tally-contracts`, frozen on 2026-12-30.
- [ ] **Capabilities, what waits (GRAMMAR 11, O178):** narrowing below a whole capability (`Dir`, `readOnly`, `net.only`), when
  paths can be kept inside a folder by the operating system on every target; grants of escape hatches, when dependencies exist;
  the `build.sol` sandbox, when `build.sol` exists.
- [ ] **gol (GOL.md):** start at v0, so that it lowers onto a sol that has stopped moving.
- [ ] **gol: generics across the boundary** (GOL.md 11): whether a generic gol function can be called from sol, and how a sol
  generic instantiated with a `shared` type is laid out. Decide when gol starts.
- [ ] **gol: where it desugars.** The sol parser has a `Language` flag and gol nodes in the shared AST. Does gol become sol's AST, or HIR, at
  one boundary? Decide before gol is built, or every stage grows `if language == Gol`. (review AR9)
- [ ] **gol: one `weak` or several.** `Fn{weak w, item => ..}` (GOL.md 4): the parser reads `weak` before every captured name, because `item`
  after the comma is a parameter. GOL.md should say so, or let one `weak` cover a list.
- [ ] **gol: the collector, `Sync<T>` locking, `gol explain`** (GOL.md 11): when gol starts.
- [ ] **The agent reference page** (GRAMMAR 9, open list): once `testSolang` compiles and passes.
- [ ] **std packages beyond the prelude** (docs/PRELUDE.md 8): drafted when a sample needs them. Decided for `std.fs`: file writes are
  buffered; `close(this) Res<none, IoError>` flushes and reports; dropping a written file without it does nothing, so the write can be
  lost, and the docs say so.

## Design questions found while implementing

Add them here as they come up; each one leaves as an O-decision in GRAMMAR.md (and moves to TODO-DONE.md). The last
round was decided on 2026-12-30 as O181.

- **The signatures of `Fs`** (PRELUDE 8, 11): only the names are listed. Built as tally calls them:
  `readToString(&this, path &str)` and `write(&this, path str, text str)`, so a path is borrowed by one and taken by the
  other. Should both borrow (tally would write `&f".."`), or take a type that both a `str` and a `&str` can be?
- **Open ranges and `drain`** (GRAMMAR 1.6, 2.3): a bare `..` is a value of a `std` struct (`RangeFull`, not in the
  prelude), and `[dyn]T.drain(..)` takes every element out and gives the memory to the iterator. Not built, because
  nothing says what they are: the types of `a..` and `..b`, and `drain` of a part of an array.
- **`[dyn]T.(slice)`** is in neither GRAMMAR nor PRELUDE 4, and tally calls it ("copy out"). Built as called: a new array
  with a `.copy` of each element, `where T: Clone`. Should PRELUDE name it?
- **`toLeBytes`** is in no list of PRELUDE 4, and tally calls it. Built as called: `toLeBytes(this) [N]u8` on the integers of a
  fixed width. Should PRELUDE name it, with `toBeBytes` and the ways back?
- **`Debug` of a `distinct` type** (5.13, 5.14): it is implicit, and the default body of `Debug` handles a struct and an
  enum only. Is `AccountId.(1)` written `AccountId(1)` or `1`? Nothing is built until this is decided, so `assertEq` on a
  `distinct` value is `BoundNotMet`.

- **The names of `Align`:** GRAMMAR 5.1 gives `FormatSpec` an `align Align` and no variants. `std.fmt` has
  `Align(Unset, Left, Center, Right)`, `Unset` being a spec without `<`, `^` or `>`, which each value takes as it likes
  (text to the left, a number to the right). Is that the set and are those the names?
- **The base cast of a `distinct` limited type:** `Level := distinct u8 limit 1..=5` casts to `u8 limit 1..=5` (2.10), which
  is not written as a cast target. Should `u8.(level)` work, or is a named alias needed (`u8.(Small.(level))`, as built)?

- **`for` over a `Map`:** decided by the language's author on 2027-01-01 and built: over a `&Map` the two names of
  `for a, b in x` are the key and the value, not the index and the element, so 5.5 should say so. Still open: what one
  name binds (`for entry in &map`), and a loop over a `Map` by value or by `&mut`; none of these is built.
- **`Hash` and `Hasher`** (5.14): GRAMMAR only says "as Rust". Decided by the language's author on 2027-01-01 and built:
  `hash(&this, hasher &mut Hasher)`, with `Hasher` a struct of `std.cmp` (`write(u64)`, `finish() u64`). PRELUDE should
  list it; should it be in the prelude, so that a written impl needs no import? `type HashNumber := u64` in `cmp.sol`
  is not used.
- **`Map.getMut` and `remove`** (PRELUDE 4): `remove` is listed without a signature and `getMut` is not listed. Built as
  tally calls them: `getMut(&mut this, key &K) ?&mut V` and `remove(&mut this, key &K) ?V`. Should PRELUDE list them so?
- **The example of the arguments:** `args()` gives an iterator now (PRELUDE 8), so `args().iter().skip(1)` in the
  example of GRAMMAR 11 would be `args().skip(1)`.

## The samples (`testSolang`, for their owner)

- `tally/src/hash/hash.sol`: `const fingerprint` calls `Entry.lines`, which `ledger.sol` declares `pub lines` and not
  `pub const lines`. By GRAMMAR 5.29 that is `NotConst`.

Sample files are not edited here.

- `tally/src/lib.sol` has a run of `pub import` lines: `SeparateImports` once that is built (O169).
