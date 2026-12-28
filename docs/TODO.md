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
- [ ] **`main`, what is left:** `MultipleMain` (see the design questions). `Res.Ok(none)` is `NotYetSupported`, so a `main` ends with `.Ok`.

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
  references; `?T` is `Option<T>`; `.Some(x)` and `.None` take the enum from the expected type; `?` returns the same-named `#[pass]` variant; layout, MIR and interpreter. Open: `Enum.VARIANTS` (see the design question), `Display` of the other enums, which prints the variant name,
  `Tag<E>`, a constant expression as a value (only literals so far), enums `as` an integer and `#[repr]`,
  `shared` and view enums, bounds on the parameters of an enum, names bound in an or-pattern, a
  cast of the payload in `?`, an enum as a `const`.)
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
  call of a trait method borrows nothing of `this` for an associated type that an impl gives as `&T` (design question).)
- [ ] **8. Unwinding:** a panic runs the drops on its way out (GRAMMAR 5.30).
  (Built: every call, check and drop has an unwind path in the MIR, which borrowck elaborates like any other drop; `panic`, `todo`,
  `unreachable` and an index past the end are panics now; a `main` that panics ends the tester with 101; a panic in a `drop` while
  unwinding is `PanicInPanic`. Open: the location of a panic; `catch`, `setHook` and `PanicInfo`; `panic = "abort"`;
  `assert` and its relatives are still `todo()`, so they panic whatever they are given.)

### Limited loops: what is left of O153

`for <head> limit N { } else { }` is built for `for cond` and `for { }` (TODO-DONE.md). Left: a loop over items is not typed yet, so
neither is `it` in its `else`.

### Decided, not built yet
- [ ] `tryFrom` and `lossy` between a float and a C type: `NotYetSupported` (see the design questions).
- [ ] What is left of O161 (GRAMMAR 2.10, 5.15): casts of generic `distinct` types; array casts (`This.[array T]`);
  `pub This.()` for `FmtError` in `std`; `AccountId` of `testSolang/tally` needs `distinct pub u32` (the user's file).
- [ ] What is left of owned text and `[]T` (GRAMMAR 3.3, 5.15): `len()`, indexing and `&[..]T` of a `[]T`; `.copy` on a
  `&str`; `pad`; a loop over the characters of a `&str`.
- [ ] What is left of f-strings (GRAMMAR 5, format specs): every spec but `?` (width, fill, precision, `x`, `#?` ..), `fstr".."`, and
  `Display` of `char`, the floats and enums, which the samples put into `{}`.
- [ ] In a `Display` impl, `f.write(&make())` is `BorrowOutlivesValue` ("what is behind `f` is used after the function ends"): the
  borrow of the text is taken for one that the `Formatter&` keeps. The same call on a plain struct passes.
- [ ] O157: `#[operator("-")]` on `Neg.neg`; an alias of a type that borrows needs its `&`; an integer `**` with a negative exponent panics
  in the interpreter (it is `NotSupported` there)
- [ ] `Debug` and `PartialEq` of `std` types that lack them (`str`, `char`, the floats, arrays): `assertEq` on one is `BoundNotMet` until then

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

### Slice 4: compile time

How it works is in the pipeline plan (the DECIDED points on templates, inference and `const` expansion); what the language says is
GRAMMAR 2.5, 5.13, 5.14 and 5.29. One commit per step, each usable on its own. Today a `const` in a body works, a package constant
and an array length may be any `const` expression, and `const if` does not parse.

- What step 3 left: const generics (`<const N uint>`) do not parse, so `[N]T` only takes a constant; `[_]T` in a
  signature and array literals are not built, so no fixed array can be made yet; a type whose length needs the size of
  that type (`struct S(a [sizeOf<S>()]u8)`) is said as `NotYetSupported`, not `ConstCycle`; the type-checked crate is
  typed again for every round of lengths that need each other.
- What step 4 left: a constant that depends on `This` (a default of a trait, one of a generic impl) is not checked when
  it is compiled, only when it runs; `ZeroLimit` is for a name of a constant, not for `N - N` or `T.N`; a method block
  takes no constants (see the design questions); `int.MAX` and `int.MIN` of `std` are worked out at every use.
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
  a declaration; `const match` on a type has no guard and binds the whole info; `get` wants a reference and a field of
  what it refers to.
- [ ] **7b. What implicit traits still lack (5.14):** generated bodies for enums (needs variant payloads in reflection, 6c) and
  for `distinct` types (`PartialEq`, `Debug`, `PartialOrd`, `Ord`: needs the base value), so today only a struct has `==` and
  `Debug`; the text of `#[debug(expr)]` and `#[skip(..)]` in generated bodies (needs `attrs` in reflection; a type that has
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

### Later
- [ ] Closures and captures, iterators
- [ ] Async: `task`, `spawn`, `spawn.parallel`, async closures
- [ ] Concurrency, FFI, `unsafe`
- [ ] Patterns (`is`, slice patterns), type aliases, limited types
- [ ] Rust-spelling faults and fixes (O142): the two tables, `sol fix`, `sol fix --suggested`, `sol check --json`
- [ ] `Sol.toml` driven multi-crate builds

### Lang items: what is left

- [ ] `MissingLangItem(kind)`, raised when lowering or typeck first asks for an item that is not marked (pipeline plan, O143). With
  the embedded `std` none can be missing, which a test checks; it is needed once `std` can be swapped (`SOL_PRELUDE_PATH`).

## Finish line for v0

- [ ] `testSolang/sol` (the calc sample) compiles and its tests pass
- [ ] `testSolang/tally` compiles without sections 10 to 12 (or with them, if they are accepted by then)

## After v0: the compiler in sol

The compiler is to be written again in sol, so it has to run on Windows too.

- [ ] A Windows target for the LLVM backend: an operating system in `Target` (the sizes of `CLong`, `CWChar` and `CChar`),
  `write` of the Windows C runtime (32-bit lengths) for panic messages and `std`, linking (MinGW, which also cross-compiles
  from Linux), and the Unix-only exit status in the tests.
- [ ] What a compiler needs from `std` and the FFI: reading and writing files (Capabilities below is decided first) and calls
  of LLVM through its C interface.

## Parked, and until when

- [ ] **Contracts (GRAMMAR 10) and strictness levels (12):** decide at v0, once `testSolang/sol` compiles and its tests pass; contracts need
  the const evaluator of slice 4. Prune them when deciding (the simplicity score).
- [ ] **Capabilities (GRAMMAR 11):** decide before `std` gets files or the network, whose APIs they change.
- [ ] **gol (GOL.md):** start at v0, so that it lowers onto a sol that has stopped moving.
- [ ] **gol: generics across the boundary** (GOL.md 11): whether a generic gol function can be called from sol, and how a sol
  generic instantiated with a `shared` type is laid out. Decide when gol starts.
- [ ] **gol: the collector, `Sync<T>` locking, `gol explain`** (GOL.md 11): when gol starts.
- [ ] **The agent reference page** (GRAMMAR 9, open list): once `testSolang` compiles and passes.
- [ ] **std packages beyond the prelude** (docs/PRELUDE.md 8): drafted when a sample needs them.

## Design questions found while implementing

- `#[noBaseCast]` (2.10) turns the cast out off everywhere, so also the declaring package cannot read the base of its own type. Should it
  stay available there, as the cast in is (O161)?
- O161 has no cast from `&base` to `&T`, so how does `std.str` make a `&str` of checked bytes, or of a `StringBuilder`, without a copy?
- `get` of 5.13 is listed as a prelude function, but a prelude name cannot be reused (4.1), so no function could be called
  `get`. Today it is reflection's only where nothing else is called `get` and it has two arguments.
- 5.13 does not say whether `name()` of a type of another package, or of a generic instance, is qualified (its type arguments are
  in it, also in the generated `Debug`). Today it is the name as a fault would write it.
- 5.13 says a call of `constPanic` is always evaluated by the compiler where it is kept. In a `const` function, is
  `if n > 0 { n } else { constPanic("..") }` a run-time branch? The compiler makes such a call only when it runs the
  function; in a function that is not `const`, every one that no `const` statement drops is `ConstPanic`.
- May a method block declare an associated constant (`S::{ const N u8 => 3 }`)? `method_block` in GRAMMAR 2.3 lists no
  `assoc_const`, which stands in a trait or an impl. The parser does not take one.
- GRAMMAR's `array_type` is `'[' INT ']' type`, and only a const generic is shown as a name there (`[N]u8`). May a
  length be any `const` expression (`[SIZE * 2]u8`)? The compiler takes one, of type `uint`.
- `const N := 4` is an `int` (5.24), so `[N]u8` is `MismatchedTypes` and needs `const N uint := 4`. Should an untyped
  integer constant take the type of its use?
- May an associated type leave a lifetime out, as in `type Item := &T` for `get(&this) This.Item => &this.value`? Rust says no. The
  compiler reads it as if the method wrote `&T`, so it borrows from `this`.
- 3.1 says what `MutBorrowsView` is for a view with one lifetime. Is `&'a mut Pair&['a, 'b]` in a type with several a fault too? It is
  accepted.

- The GRAMMAR 2.11 example `struct Entry(key K, value V)::{ key(&this) .. }` has a field and a method named `key`, which 2.3 and
  5.26 call `FieldMethodClash`. The compiler faults it.
- GRAMMAR 2.7 names no fault for a positional argument of a variant with named fields; the compiler uses `StructPositionalArg`.
- GRAMMAR 5.11 puts `NoValueVariant` and `ManyValueVariants` at the declaration of a type that is used with `?`; the compiler reports them
  at the `?`, which is where the use is seen.
- GRAMMAR 5.6 does not say what `.A(x) | .B` is, where only some alternatives bind `x`, nor whether `mut x | x` may differ. Which fault?
  Typeck accepts both today; the MIR builder leaves a body with the first out, and the first alternative's `mut` counts.
- GRAMMAR 5.19 names `MultipleMain`, but two `pub main` in one root package are a `DuplicateItem` already. Which one, or both? The
  compiler reports `DuplicateItem`.
- The AST printer writes a method of an `impl` block as `P::f(..)` inside the block, which does not parse again (found with
  `unsafe`, not caused by it).

- GRAMMAR 4.1 says a local may not reuse the name of "an import". Built: a name an explicit import binds, of any kind; a glob import
  counts only for its functions and constants.
- `testSolang/sol/src/parser/parser.sol:31` has a parameter `tokens` while the file imports the function `crate.lexer.tokens`, a
  `ShadowedName`. Sample files are not edited here; the owner of `testSolang` fixes it.

- GRAMMAR 2.5 gives a package constant a name only (`global`), yet the parser reads `const (a, b) := ..` at package level and lowering
  reports `NotYetLowered`. Which fault should it be?

- GRAMMAR 5.13 says `const` code cannot call a non-`const` function but names no fault for it. Which one? It is `NotYetSupported`
  until then.
- A division by zero in a constant is `ConstPanic` by GRAMMAR 5.15 ("always panic") and `ConstDivideByZero` by 5.31 (and so
  `MIN / -1`: `ConstPanic` or `ConstOverflow`). Built: `ConstDivideByZero` and `ConstOverflow`.
- GRAMMAR 5.13 does not say whether a computed type may stand in a signature. The pipeline plan forbids it with a new fault, "e.g.
  `ComputedTypeInSignature`", which GRAMMAR does not have.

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
- GRAMMAR names no fault for these, so typeck reports `NotYetSupported`: an associated function called on a value and a method called on its type (`Point.read(p)`: is that allowed?).
- GRAMMAR 5.7 and 5.38 do not name the fault for a struct literal without `..` that leaves a field out, also one with a default. Typeck reports `MissingArgument`, reading "a struct is built like a call".
- GRAMMAR 7.1 names `UnknownName` / `UnknownItem` for a name that does not resolve. Typeck reports `UnknownItem` for an unknown field or method, and `PrivateItem` (resolve's name) for one it may not see.
- A method written on a plain alias in the alias's own package (`type A := Data`, `A::m`) is collected as a member of `A`, so a second `m` on `Data` is not reported as `DuplicateItem`. Typeck finds it; collect or resolve should attach it to `Data`.
- GRAMMAR 3.3 makes `&O` short for `&O..` when `O` is declared `distinct []U`. Is a `distinct` of such a type (`type Name := distinct str`) one too? Layout reports a reference to any `distinct` of a `distinct` as `Unsupported` for now.
- The pipeline plan writes the host function as `write(fd i32, buffer Ptr<u8>, length uint) int`. GRAMMAR 5.21 makes `uint` and `int` there `NotCType`, so step 6 declares it `write(fd CInt, buffer Ptr<u8>, length CSize) CSSize`, which needs casts to and from C types first.
- GRAMMAR 5.21 lists `CLong.(c)` as lossless only into `i64`/`u64` and wider, though "on every target" would also let it into `int` (no target has a `long` wider than a pointer). Typeck follows the table: `LossyCast`.
- GRAMMAR 5.21 says nothing about casts from one C type to another (`CLong.(cInt)`) or between a C type and a float. Typeck reports `NotYetSupported`.
- GRAMMAR 5.21 does not say whether a reference (`&i32`, `&mut Point`) may be in a foreign signature. Typeck reports `NotYetSupported` for it, and `NotFfiSafe` for text and arrays that own memory.
- **Methods of the numbers:** `docs/PRELUDE.md` 4 names them without signatures. Built: `abs(this)` of the signed integers and floats
  (none for the unsigned ones), `min(this, other)` and `max(this, other)`; for floats the one that is not `NaN` wins.
- **`MaxValue` and `MinValue`** are not in `docs/PRELUDE.md`; they are in the prelude, so `u8.MAX` needs no import.
- **Layout** (decided with the user): fields may be reordered, a compiler-chosen enum tag is the smallest that fits, and a primitive is aligned to its size. GRAMMAR 5.31 leaves layout unspecified, so it needs no change unless it wants to promise the tag size.
- What does `return` inside a parameter default mean, and may a default read `this` (GRAMMAR 5.38 says "parameters declared before it")? Neither is built.
- **Printing a reference.** PRELUDE.md 4 has `println` take a `&str` with no `impl` for it, and GRAMMAR's `type_head` cannot write one
  (`str::impl` only). Built: the compiler gives `&T` the `Display` of `T`, and only that trait. Should it be a rule of the grammar?
- **`println()` alone** (PRELUDE.md 4) needs a default for a parameter typed `impl Display`: `value impl Display = ""` leaves the type
  parameter to be decided by the default, which GRAMMAR 5.38 does not say. Not built, so the default and each call without it are `NotYetSupported`; `panic.sol` declares `todo` this way.
- **A user's sink.** `Formatter&(sink &mut dyn Sink)` has a private field and no constructor outside `std`, so how does a user format into a
  sink of their own?
- **Formatter and sinks (decided with the user; the signatures are in GRAMMAR, O158, the rest is not yet).** One formatting path for strings, files and the console:
  - `pub type FmtError := distinct none` only means "stop"; anyone may construct it. The sink keeps its own real error.
  - `pub trait Sink { write(&mut this, text &str) Res<none, FmtError> }`, `pub struct Formatter&(sink &mut dyn Sink)` (one concrete type), `Display` has `fmt(&this, f &mut Formatter&) Res<none, FmtError>`, `Debug` has `debug` (O158).
  - `toString()` returns `str` and panics when a `fmt` fails. `println` and `eprintln` return nothing and drop errors.
  - File writes are buffered; `close(this) Res<none, IoError>` flushes and reports. Dropping a written file without `close` does nothing: the write can be lost, and the docs say so.
  - Width and alignment: the value is rendered into a temporary string, then padded.
  - **To change to match:** the `Display` impls of `testSolang` omit the return type and write `Formatter` without its `&` (O158).
  - A `FmtError` is written `FmtError.()`, a default cast that `std.fmt` declares (O161).
- The `&mut` base cast of a `distinct` type needs `unsafe` (GRAMMAR 2.10), and no fault is named for one outside it:
  `UnsafeCall` is about calls. Today it is `NotYetSupported`.
- **What is `fstr".."`?** The lexical rules say it "builds the formatting arguments, it does not allocate a string" (Rust's
  `format_args!`, `[later]`), but not what value that is. What is its type, and can a signature name it? It borrows the values in its
  `{}`, so may it be stored or returned? Does everything that takes `impl Display` accept it, or only particular functions? A
  suggestion, not a decision: an unnamed value that is `Display` and borrows what it shows.
- **Two items with one `#[lang(..)]` kind, or a kind the compiler does not know.** Operators have `DuplicateOperator` and
  `UnknownOperator`; no fault is named for a lang item. Today the first counts and an unknown one is ignored; a test keeps `std`
  free of both.
- **For GRAMMAR 5.15 (decided with the user on 2026-12-28, built):** `T.tryFrom(x)` with a float is `Some` only when `T` holds
  exactly `x`: `u8.tryFrom(1.5)`, `f32.tryFrom(16777217)` and `f32.tryFrom(0.1)` of an `f64` are `None`. A NaN is one in both float
  types, so it stays `Some` between them; to an integer it is `None`.
- May `std.ffi` convert a float to a C type and back with `tryFrom` and `lossy`? GRAMMAR 5.21 names the integers only.
- `Enum.VARIANTS` is a "constant `[..]Enum`" (2.7), but `[..]T` is only a type behind a pointer (3.3). Is it a
  `&'static [..]Enum`, a `[N]Enum`, or a place that is used as `&Enum.VARIANTS`?
