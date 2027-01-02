# TODO

What is left to build and decide for sol (and later gol). When an item is done, **move it to [TODO-DONE.md](TODO-DONE.md)**
with the date and the commit; do not tick it here. The full plan for each slice is in `docs/compiler-pipeline-plan.md`
(gitignored, local only); the language is `GRAMMAR.md`, gol is `GOL.md`, the prelude `docs/PRELUDE.md`.

**The core (GRAMMAR sections 1 to 9) is frozen for v0.** Change it only when the implementation finds a real problem,
and record the change as the next O-decision (O143 onwards).

## Implementation: sol, what is left

The four slices of the pipeline plan are built (TODO-DONE.md). What follows is what each part still lacks; it comes with
what first needs it. Checked against the compiler on 2027-01-01.

### Types, traits and generics
- [ ] **The parser** reads no type arguments in front of a static call (`L<int>.make(1)`, `Ptr<u8>.null()`) and no bounds in
  a type or impl head (`Wrap<T: Area>::`); `::where` does.
- [ ] **Bounds:** on a parameter of a struct or an enum; with type arguments or `Type =` bindings (`T: Get<Item = int>`); on
  an associated type; `This.method()` without a receiver. The bounds of an impl are not checked where a type is asked for a
  trait: `[dyn]S` passes `T: Debug` when `S` has no `Debug`. `UnsizedByValue` is not checked, and a `?Sized` parameter used
  by value is not rejected.
- [ ] **Generic traits:** a call on a type does not choose between two impls of one trait by its argument (`x.like(true)`
  with `Like<int>` and `Like<bool>`), only a call through a bound does; an associated type of a generic trait is not told
  apart by the arguments; there is no `dyn` of one.
- [ ] **Calls:** `Trait.m(x)`, `Type.Trait.make()` and `Point.read` as a value (with O167), so an `AmbiguousMethod` cannot be
  resolved; a trait imported under another name is not seen as in scope; type arguments on a call of a default method.
- [ ] **Associated types:** `AssocTypeDefault`, and `This.Item` outside the signatures and bodies of a trait or an impl.
- [ ] **Trait objects:** `dyn A + B` and marker bounds; a method that names `This` (`NotCallableOnDyn`, 5.18).
- [ ] **Operators:** prefix `-` on a user type (see the design questions), an impl or bound with type arguments
  (`V::impl Add<int>`), `*Assign` impls for primitives, `Index` and `IndexMut` (only `[dyn]T` and slices are indexed),
  operators on `&str` and other `distinct` references, `T.Output` while `T` is an undecided number.
- [ ] **Monomorphization:** `InstantiationTooDeep` is fixed at 128 until `Sol.toml` is read, and a default whose type names
  a type parameter of a generic function cannot be omitted.
- [ ] `UntypedGenerator` and `UntypedReceiver` (GRAMMAR 5.7): nothing reports them.

### Enums and patterns
- [ ] **Enums:** values given `as` an integer (`enum E as u8 (..)`), `E.VARIANTS` (O172), `Tag<E>`, bounds on the
  parameters, `shared` and view enums, a cast of the payload in `?`.
- [ ] **`#[repr("u16")]` on an enum is silently ignored** (`sizeOf` gives 1): build it or report it. Niches are not used.
- [ ] **Variant blocks** (5.8): a chain or `->` on a variant with several fields; `->` through a reference when another
  variant has a payload; a scrutinee whose type is only known later; `str.` as the function of a block; `it` in the block
  of a variant without payload; the hint of `UnknownChainVariant` as a fix.
- [ ] **Patterns:** a guard on an or-pattern whose name is moved; a literal against a field that is a reference
  (`.Said("hi")` on a `&str` payload); the `UnreachableArm` warning; labelled blocks.
- [ ] `Res.Ok(none)` is `NotYetSupported`, so a `main` ends with `.Ok`.

### Ownership and borrowing
- [ ] **`AutoClone` for some type arguments only** (`P<T: AutoClone>::{ impl AutoClone {} }`, 2.3), so a generic type of the
  program is `AutoClone` only if `T` does not matter; a generic type cannot give a `T` by value from `&this`.
- [ ] **Drops:** `onExit`; a `match` with a guard that may write is not lowered when its value needs dropping.
- [ ] **Boxes of what has no size:** `*p` on a `*dyn T` or a `*[]T` is `NotYetSupported`, and such a box is not freed.
- [ ] **Lifetimes not read:** a signature with `dyn`, `impl`, `Fn(..)` or a type alias, so anything comes out of anything
  there; lifetimes on a local; bounds in a block's head; an impl's signature is not held to its trait's; view aliases and
  trait lifetimes in a bound. Dropping a value that holds references counts as a use, also a `[dyn]&T`. A generic call of a
  trait method borrows nothing of `this` for an associated type given as `&T` (a fault by O168).
- [ ] **Lifetimes told apart only for a `This`:** a result or a `this` written otherwise (`Two&['a, 'b]`), and a value
  something was written into, borrow all by each.
- [ ] **Panics:** no location in the message; `catch`, `setHook` and `PanicInfo`; `panic = "abort"`.

### What the borrow check does not follow
- [ ] A value taken out of a guard of a `RefCell` (`replace(&mut *cell.borrowMut(), v)`) is taken to borrow the cell,
  so a function with a `&RefCell<T>` cannot return it.
- [ ] A function that is given a closure (`impl Fn`) and calls it with a reference does not say that the closure may
  keep it in what it captured, so the reference can end first.
- [ ] A closure that writes into one of its captures is taken to put every other capture there, which rejects more
  than Rust does.
- [ ] A `Cell` behind a `T` or a `dyn` is not known to the reader of a signature: a trait method with `&this` that stores
  an argument borrows nothing of it for its caller.

### Closures, iterators and `for`
- [ ] **Closures:** a `Fn` bound on a struct or an enum is not held to.
- [ ] **A function as a value:** a built-in, `unsafe` or foreign function, one used in a template, and `int.` or `str.` of
  text are `NotYetSupported`.
- [ ] **`for .. in`:** a `T` with an `IntoIterator` bound, whose iterator nothing picks yet; a map by `&mut`; a `[]T`, and a `[N]T` by value; a `limit` on a loop over items; ranges without both
  ends, and of `char`. `ArrayItemsMut` must not be `Clone`: two of them would give the same `&mut` out.
- [ ] **Generators:** the array cast a type declares itself (`This.[array T]`), which needs `impl IntoIterator<T>`;
  `collect` into such a type.
- [ ] **`impl Trait` as a return type:** a method of a trait may declare it and an impl names its type, but it is not
  called through the trait, and an impl does not write `impl` itself; not
  with type arguments on the trait (`impl Into<Path>`), and a function whose only result is its own call is
  `NotYetSupported`. What such a result borrows is not read from the signature, so it is taken to borrow every argument.
- [ ] The counter loops of `std` (`for index < length`) could be `for .. in` a range; agents copy them.

### Arrays and `std` methods
- [ ] **Missing methods of PRELUDE 4:** `[dyn]T` `tryPush` (see the design questions); `[]T` `intoDyn`
  and `intoBoxed`; `Map` `[k]` (see the design questions); `floor` and `root`; `f64.NAN` and the like; `bool.parse`,
  `char.parse`, `f32.parse`, `isAlpha` of more than ASCII.
- [ ] **Pointers** (5.31): `add` panics on overflow instead of wrapping; `alignOf`, `null`, `addr`, `offset` and the rest; the
  anchored slices `sliceIn`, `sliceMutIn` and `sliceStatic` (O152), which `sliceOf` of `std.collections` becomes;
  `free` and `realloc` over `PtrMut<CVoid>` (5.21).
- [ ] **Order of a slice's parts:** `SliceParts` and `Utf8.text` rely on a `&str` or a slice being pointer then length.
- [ ] **`unsafe trait` and `unsafe impl`** (with O175), `unsafe` casts, and the `&mut` base cast of a `distinct` type.
- [ ] **`async`** and the rest of concurrency.

### Decided, not built yet
- [ ] O189 (GRAMMAR 2.6): `pub mut x int` is assignable from other crates; `mut(crate)` also makes a field readable in
  the crate; the warning `RedundantVisibility` (`pub(crate) mut(crate)`, `mut` without `pub`), with its fix and its
  section in `explain.md`; a struct update in another crate needs `pub mut` on each field.
- [ ] O188 (GRAMMAR 3.3, 5.15, PRELUDE 4): references to owners. For a fixed-length owner a concrete `&O` is the view,
  `&mut O` a reference to the owner (one pointer) and `&mut O..` the mutable view; generic `&T`/`&mut T` refer to the
  owner and coerce to the view; `T..` is `T` for a non-owner; an impl on a fixed-length owner is also one for `O..`;
  `ViewNotOwner` (and its section in `explain.md`); `Map.get`, `getMut`, `contains` and `remove` take `key &K..`.
  This fixes `list[0] = "w".copy`, `replace(&mut text, ..)`, a generic `*slot = value` and `*text = "y".copy`.
- [ ] O187 (GRAMMAR 5.20, PRELUDE): the aliases `RcMut<T> := Rc<RefCell<T>>` (`std.cell`), `ArcMut<T> := Arc<Mutex<T>>`
  and `ArcRw<T> := Arc<RwLock<T>>` (`std.sync`), each with the cast `This.(value T)` written on the alias.
- [ ] O186 (PRELUDE, `std.path`): `Path` is owned and `&Path` borrows it, as `str` and `&str`; `PathBuf` is gone, and
  `PathBuilder` builds one (`PathBuilder.()`, `push(part)`, `.build()`, `Path.(builder)`), as `StringBuilder` does.
- [ ] What is left of `#[if(..)]` and `#[repr(..)]`: `test` is the only condition; it is read on items, methods and
  imports and refused on fields and variants, but **still silently ignored** on statements, parameters, match arms,
  arguments and items inside a body. `repr` is `"u8"` to `"u64"` on an enum only; `"C"`, `align` and `packed` are
  `NotYetSupported`.
- [ ] What is left of O185 (GRAMMAR 5.24): `CStr` owned and `&CStr` as one pointer, and the literal `c".."` as a
  `&'static CStr`, which does not parse yet. `DenseMap` is not built.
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
- [ ] O178 (GRAMMAR 11, 5.19): capabilities, one step each, test first. Built so far (TODO-DONE.md): `main(sys System)`
  in both backends with a `System` of `fs`, `env` and `process`; `Fs.readToStr` and `Fs.write` on the real files and on
  a test's; `Env.var`; `Process.run`; `CapabilityAttribute`; tests that take an `Fs`, an `Env`, a `Process` or a
  `System`; and `#[real(..)]` with `NoTestBackend`. Left: `Stdin`, `Clock`, `Rng`, `Net`, `Env.currentDir`, the rest of
  `Fs`, step 4, `TestControl` of step 5, and step 6.
  1. `System` in the prelude and `main(sys System)` (with or without `Res`) accepted by `BadMainSignature`; the runtime makes the
     `System` and passes it, in the interpreter and in the LLVM backend.
  2. The capability types of PRELUDE.md 8 (`Fs`, `Env`, `Stdin`, `Process`, `Clock`, `Rng`, `Net`), each one concrete type with a
     private backend, marked `#[capability(kind)]`, with no public constructor, `Default` or base cast; `CapabilityAttribute` outside `std`.
  3. `std.env.args()` (ambient) and the methods the compiler in sol needs first: `Fs.readToStr`, `Fs.write`, `Env.var`,
     `Process.run`; host functions in the interpreter, libc in the backend. Then the rest of PRELUDE.md 8.
  4. `System.ambient()` with `[capabilities] self = ["ambient"]` in `Sol.toml` (PROJECT.md), `MissingGrant` without it.
  5. Test backends and `TestControl` (in-memory `Fs`, a clock that moves when told, a seeded `Rng`, `Stdin` and `Env` set by the test),
     `#[real(..)]` and `NoTestBackend`: with `sol test`.
  6. Later, in the tools: what each function can reach (`sol doc`, hover, `sol check --json`, 11.3).
- [ ] O177 (GRAMMAR 1): `implies` is a keyword, but as a name it is `ExpectedExactToken`, not `ReservedKeyword`.
- [ ] O175 (GRAMMAR, review of the whole grammar): an unsafe impl is written `Type::impl unsafe Trait`; one-line `extern "C" ( .. )`
  blocks with `,`; the default cast `This.()` in `cast_def`; generics and `where` on methods in a block; a closure never coerces to an
  `extern "C" Fn` (`NotFfiSafe`); variadic promotions suggest `CInt.(x)`. Check each against the parser and typeck when its area is next touched.
- [ ] `tryFrom` and `lossy` between a float and a C type: `NotYetSupported` (see the design questions).
- [ ] What is left of O161 (GRAMMAR 2.10, 5.15): casts of generic `distinct` types; array casts (`This.[array T]`);
  `pub This.()` for `FmtError` in `std`.
- [ ] What is left of owned text (GRAMMAR 3.3, 5.15): `.copy` on a `&str`, `pad`, `+` on a `str`.
- [ ] What is left of f-strings (GRAMMAR 5): `fstr".."`, and `Display` of enums without an impl, which prints the variant name.
- [ ] In a `Display` impl, `f.write(&make())` is `BorrowOutlivesValue` ("what is behind `f` is used after the function ends"): the
  borrow of the text is taken for one that the `Formatter&` keeps. The same call on a plain struct passes.
- [ ] O157: `#[operator("-")]` on `Neg.neg`; an alias of a type that borrows needs its `&`; an integer `**` with a negative exponent panics
  in the interpreter (it is `NotSupported` there)
- [ ] `PartialEq` between `str` and `&str` as a bound (`assertEq("a", "a")` is `BoundNotMet`, part of O180), `Debug` of `&mut T`, `Hash` of `[N]T`
  and `[]T`.
- [ ] **O163, formatting** (GRAMMAR 5.1): `Formatter.(&mut sink)` as a public cast instead of `Formatter.make`; `Debug` of `&T`, `&mut T`
  (today only `Display`); then `fstr".."` as `FmtArgs&`, and `Sink.writeFmt`. Decided with the user before: `println` and `eprintln` return
  nothing and drop errors; width and alignment render the value into a temporary string, then pad it.
- [ ] **O164, reflection** (5.13): `field.get(value)` instead of the function `get`, in the compiler and in `std` (`cmp.sol`, `fmt.sol`);
  `name()` without type arguments, `fullName()`; `NotConst`; `constPanic` in a branch of a `const` function; `ComputedTypeInSignature`.
- [ ] **O165, `distinct`** (2.10, 3.3): the `unsafe` cast from `&base` to `&T`, `UnsafeCast` (today `NotYetSupported`), `#[noBaseCast]` that
  leaves the declaring package alone, `&Name` of a `distinct` of a `distinct` (layout: `Unsupported`).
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
- [ ] **O172** (2.7, 5.1, 5.21): `Tag<E>.VARIANTS`, and `E.VARIANTS` of a generic enum or in `const` code; `tryFrom` and
  `lossy` between floats and C types; `Debug` of `str` and `char` writes the other control characters and the bidirectional ones as `\u{..}`.
- [ ] **What is left of `.copy`** (GRAMMAR 5.6 rule 8): `[]T` from `&[..]T`, a `*T`, and a `[N]T` of elements that are not
  `AutoClone` are `NotYetSupported`. A generic `T: Clone` that stands for one of them compiles and panics when it is copied.
  Closures are not tested.
- [ ] **What is left of tuples** (GRAMMAR 5.7): named tuples (`(id: 1, name:)`, their type and patterns), a compile-time `t[i]`, and a `(..)` pattern inside a variant's payload in a `:=` declaration.
- [ ] **What is left of `sol test`** (PROJECT.md 7): it runs every test in the interpreter, one after the other. No
  `#[timeout]`, filters, `--list` or parallel runs; a test with parameters is not refused.
- [ ] **What is left of const generics** (GRAMMAR 3): `N` as a value, parameters of enums, explicit arguments (`f<4>()`), a
  length computed from `N` (`[N * 2]T`), `const N` of a type other than `uint` is not rejected, and `[_]T`.
- [ ] **What is left of limited types** (GRAMMAR 2.10): `match` on one, its `Debug`, `Clone`, `Hash` and the other traits of
  the base, the niches, `#[noBaseCast]`, bounds that are not a literal or the name of a constant, and `u128` bounds above
  `i128::MAX`.
- [ ] **What is left of format specs** (GRAMMAR 5.1): `x X o b e E` and `#` (`NotYetSupported`), `UnsupportedFormat` for a
  spec the type does not support, `padNumber` for a `fmt` of one's own being untested, and a float without a precision,
  which still writes its whole part only.
- [ ] **The interpreter gives a program no arguments:** `std.env.args()` is empty there, and `sol run --interpret` refuses
  them. `std.env.var` and `currentDir` are still `todo()` in both backends.
- [ ] **The range of a `for` loop with an index counts `int`** when nothing before the loop says otherwise: the body cannot
  make `x` of `for i, x in 0..3` another integer, as it can without `i`.
- [ ] **`Number`, `AnyInteger`, `SignedInteger`, `UnsignedInteger` and `Float` in `std.num`**, so that a type like `Vec2<T: Number>` can have
  fields of any number. Ordinary traits, written by hand, that a user's own type (`Fixed`, `Meters`) can implement too. The primitives get them in `num/impls.sol`.
  The contents are a proposal, to be settled when they are built:
  - `Number`: `AutoClone`, `PartialOrd`, `Add`, `Sub`, `Mul`, `Div`, `Rem` with `Output = This`, and the constants `ZERO` and `ONE`;
    `lossyToF64(this) f64` and `T.lossyFromF64(x f64) This`, which do what `f64.lossy(n)` and `T.lossy(x)` do (GRAMMAR 5.15: a float to an
    integer saturates, `NaN` is 0). The name says `lossy` as O162 asks: an `i64`, `u64` or wider above 2^53 does not fit in an `f64`. The
    restriction `noLossyCast` (12.3) has to count them too
  - `AnyInteger: Number + Ord + Hash`, signed or unsigned, as the name says: `MaxValue`, `MinValue`, the bit operators and shifts, and the `Overflowing` traits (O171)
  - `SignedInteger: AnyInteger`: `Neg` with `Output = This`, `abs`, and `unsignedAbs(this) This.Unsigned` with `type Unsigned: UnsignedInteger`
    (`u8` for `i8`), which never overflows
  - `UnsignedInteger: AnyInteger`: adds nothing, only says that there is no value below `ZERO`
  - `Float: Number`: `Neg` with `Output = This`, `abs`, `sqrt`, `floor`, `ceil`, `NAN`, `INF`

  Needs first: `Add<Output = This>` as a bound and a bound on an associated type, bounds on a struct, and `floor`. When it is built, `docs/PRELUDE.md` 4 lists them. Rejected: a trait made from a list of types (`trait Number as [f32, u8, ..]`), because no other type
  could join, and what `T: Number` can do would follow from the impls of 14 types instead of being written down.
- [ ] **`const` code calls `const` functions only** (GRAMMAR 5.29): another call is `NotYetSupported` and should be
  `NotConst`. Left of `for` in `const` code: two names (`for i, x in`), and a loop over a `[dyn]T` by value, a `Map` or
  `str.chars()`, `==` on text and the asserts.
- [ ] A constant divisor or an overflow in a function body is not a fault (`ConstDivideByZero`, 5.31); `NotStaticData` is
  not reported; `[profile] constFuel` is not read.
- [ ] A method called straight on a constant of a type, `u8.MAX.wrappingAdd(1)`, is `NotYetSupported` ("this call"): the
  constant goes in a local first.
- [ ] A second `m` on `Data` written as `A::m` with `type A := Data` is found by typeck only: collect or resolve attaches it to `Data` (O148).
- [ ] The AST printer writes a method of an `impl` block as `P::f(..)` inside the block, which does not parse again.

### Clearer faults

The goal: a fault says as much as Rust's. Steps 1 to 7 are built (TODO-DONE.md).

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
  - `CannotDerive` always says "`T` cannot be `AutoClone`" (the trait is fixed in its `#[error]`), also when `implicit.rs:285` reports it
    for another implicit trait. Seen in `testSolang/sol/src/lexer/token.sol`: "`Token` cannot be `AutoClone`: its part of type `f64` is not",
    where the trait at fault is `Debug`. Give the kind the trait's name and say it: "`Token` cannot be `Debug`: its part of type `f64`
    is not". A label on the part, and a note on the attribute that skips it.
  - `TraitItemMismatch` says only "`name` is declared unlike in its trait". Show both signatures, the trait's as a labelled place on its
    declaration and the impl's on the method, and say what differs (a parameter's type, `this` against `&this`, the return type, `const`).
  - `MissingLifetime` says only "a lifetime is left out that nothing decides". Say which reference has no lifetime and why elision
    cannot decide it (more than one reference among the parameters and no `this`), mark the parameters it could come from, and offer
    the fix with a named lifetime written in.

### Compile time

How it works is in the pipeline plan (the DECIDED points on templates, inference and `const` expansion); what the language says is
GRAMMAR 2.5, 5.13, 5.14 and 5.29.

- What step 3 left: a type whose length needs the size of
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
  and a `const` binding used as a type, `construct`, `fieldNames`/`variantNames`, `name()` of a field;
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

- What the LLVM backend still lacks: 64-bit x86 only; no location in a panic message and no `panic = "abort"`; what a test leaves
  allocated is only checked on the interpreter.
- [ ] With the first fixed array that can be made: the buffer of `print` and `println` is a `[256]u8`, not the struct `Room` of
  `std.io`.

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
- [ ] Rust-spelling faults and fixes (O142): the two tables, `sol fix`, `sol fix --suggested`, `sol check --json`
- [ ] `Sol.toml` driven multi-crate builds
- [ ] Closures not in the plan so far: async closures, `weak` (gol), `dyn Fn`, `extern "C" Fn`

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
- [ ] Closures, iterators and `for .. in` over any `IntoIterator`: what is left of them (above), of which `impl Trait` as a
  return type is the largest.
- [ ] `std.fs`, `std.env`, `std.io` and `std.process` as capabilities (O178, see "Decided, not built yet").
- [ ] The test backends of O178: `TestControl` (`#[real(..)]` and `NoTestBackend` are built), with `sol test`.
- [ ] The rest of `sol test` (PROJECT.md 7), so that the compiler in sol has its tests.

**The backend:**
- [ ] A Windows target for the LLVM backend: an operating system in `Target` (the sizes of `CLong`, `CWChar` and `CChar`),
  `write` of the Windows C runtime (32-bit lengths) for panic messages and `std`, `runtime/process.c` (which is POSIX), linking with the bundled `lld` and MinGW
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

- **The key in `map[k]`** (PRELUDE 4, `Index<I>`): is `I` the `&K` (`map[&1]`, `map["a"]` for `str` keys) or the `K`,
  which the index takes by value? And does `map[k] = v` insert a missing key, or panic as reading does? Not built.
- **`tryPush`** (GRAMMAR 5.32) gives an `AllocError`, which belongs to `std.alloc` (PRELUDE 8) and has no shape written.
  Is it a plain `struct AllocError`, or does it hold the `Layout` that was refused? Not built.

- **A `repr` too small for the variants** (5.31): `#[repr("u8")]` on an enum of 257 variants has no fault name. It is
  `NotYetSupported` so far.

- **The signatures of `Fs`** (PRELUDE 8, 11): only the names are listed. Built as tally calls them:
  `readToStr(&this, path &str)` and `write(&this, path str, text str)`, so a path is borrowed by one and taken by the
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

- **`for` over a `Map` and a `SortedMap`:** decided by the language's author on 2027-01-01 and built: one name binds the
  pair and two bind the key and the value, by value and behind a `&`, so 5.5 should say so. Still open: a loop over
  one by `&mut`, which is not built.
- **`Hash` and `Hasher`** (5.14): GRAMMAR only says "as Rust". Decided by the language's author on 2027-01-01 and built:
  `hash(&this, hasher &mut Hasher)`, with `Hasher` a struct of `std.cmp` (`write(u64)`, `finish() u64`). PRELUDE should
  list it; should it be in the prelude, so that a written impl needs no import? `type HashNumber := u64` in `cmp.sol`
  is not used.
- **`Map.getMut` and `remove`** (PRELUDE 4): `remove` is listed without a signature and `getMut` is not listed. Built as
  tally calls them: `getMut(&mut this, key &K) ?&mut V` and `remove(&mut this, key &K) ?V`. Should PRELUDE list them so?
- **`Process`** (PRELUDE 8): only the names `Command` and `run` are listed. Decided by the language's author on
  2027-01-01 and built: `Command(program str, args [dyn]str)`, `run(&this, command &Command) Res<Output, IoError>` and
  `Output(status int, stdout str, stderr str)`, the program run to its end with nothing on its standard input. PRELUDE
  should list them. Built without a decision, to be confirmed: the status of a program that a signal ended is 128 and
  the signal; output that is not UTF-8 is an `IoError`; an argument that holds a 0 is an `IoError`.
- **`Env.var` of a value that is not UTF-8** panics, as `args()` does. Should it be `None`, or give bytes?
- **A test that passes its whole `System` on** (11.5, "uses them from"): `NoTestBackend` is reported for a test that
  takes a `Process` or reads the `process` of a `System` in its own body. A function it hands the `System` to, and a
  pattern that takes the field out, are not followed, and the program panics when it is started. Should they be
  followed, or should a test that passes a `System` on ask for `#[real(process)]`?
- **`SOL_HASH_SEED`** (pipeline plan): built so that any text is a seed, and without it each run draws one, so the
  hashes of `Map` and `Set` differ between runs. The seed is fed into the `Hasher` before the key, which is FNV-1a and
  not a keyed hash like SipHash: is that strong enough against keys made to collide?
- **The words of `#[real(..)]`:** `#[real(fs, env)]` is read as both, and a word that is no kind is ignored. Should
  either be a fault?
- **The example of the arguments:** `args()` gives an iterator now (PRELUDE 8), so `args().iter().skip(1)` in the
  example of GRAMMAR 11 would be `args().skip(1)`.

## The samples (`testSolang`, for their owner)

Sample files are not edited here.

- `tally/src/lib.sol` has a run of `pub import` lines: `SeparateImports` once that is built (O169).
