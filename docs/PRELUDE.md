# sol prelude (draft v0)

The names every sol file sees without an import. The grammar (`GRAMMAR.md`) fixes the syntax; this file lists the library surface that the mock projects
(`testSolang/test/miniLang`, `comptime`, the solang ports) assume, so an implementation knows what to provide.
**Status:** `G` = already defined by a section of GRAMMAR.md, `D` = drafted here, a proposal to review. Signatures use sol syntax; `T`, `E` are type parameters.
Method names follow camelCase (O15). Nothing here is implemented.

## 1. Types

| name | meaning | status |
|---|---|---|
| `none`, `never`, `bool`, `char`, `u8..u128`, `i8..i128`, `uint`, `int`, `f32`, `f64` | primitives | G (1) |
| `str` | `distinct []u8`, owned UTF-8 text; `str..` is its unsized pointee, `&str` = `&str..` | G (3.3) |
| `StringBuilder` | `distinct [dyn]u8`; `StringBuilder.()` is empty; `.build()` or `str.(builder)` gives `str` | G (3.3) |
| `?T` / `Option<T>` | `enum Option<T>(Some(T), #[pass] None)` | G (3, 5.15) |
| `Res<T, E>` | `enum Res<T, E>(Ok(T), #[pass] Err(E))`; `#[pass]` makes the variant an early exit of postfix `?` (5.15) | G (5.15) |
| `[]T`, `[dyn]T`, `[N]T`, `[&]T`, `[..]T` | boxed, growable, fixed, borrowed, unsized arrays | G (3.3) |
| `*T`, `&T`, `&mut T` | owning pointer (made by the function `new(v)`), references | G |
| `Arc<T>`, `Rc<T>` | shared pointers; `Arc<[..]T>`, `Arc<str..>` for shared slices/text | G (3.3) |
| `Map<K, V>` | hash map, iteration order unspecified; `K: Hash + Eq` | D (decided, O49) |
| `Set<T>` | hash set, same ordering rule | D |
| `DenseMap<I, T>` | map keyed by an index type (`DenseMapIndex`), dense, ordered by index | D |
| `SortedMap<K, V>`, `SortedSet<T>` | sorted by `K: Ord` (a B-tree) | D |
| `Range<T>`, `RangeInclusive<T>` | values of `a..b`, `a..=b` | G (5.9) |
| `System` | the capabilities `main(sys System)` receives (GRAMMAR 11.1, O178): `fs Fs`, `net Net`, `process Process`, `env Env`, `stdin Stdin`, `clock Clock`, `rng Rng`, each a type of the package below; `System.ambient()` with `[capabilities] self = ["ambient"]` | G (11) |
| `Formatter&` | what `Display` and `Debug` write into; holds a `&mut dyn Sink`, made with `Formatter.(&mut sink)`; `write(&mut this, text &str) Res<none, FmtError>`, `writeChar(&mut this, ch char) Res<none, FmtError>` | D (O163) |
| `TypeInfo`, `FieldInfo`, `VariantInfo`, `AttrInfo` | compile-time only reflection values | G (5.13) |
| `Tag<E>` | the tag of the enum `E` (a variant without its payload): `Tag<E>.(&e)`, `Tag<E>.VARIANTS`, `tag.name()`, `Tag<E>.tryFrom(v)` | G (2.7) |
| `Flags<E>` | the bit set of a `#[bitflags]` enum: `\|`, `&`, `^`, `!`, `has`, `insert`, `iter`, `NONE`, `ALL`, `truncate`, `tryFrom` | G (2.8) |
| `T limit range` | limited types (`type Percent := u8 limit 0..=100`), conceptually `Limit<T, range>`; `tryFrom` in, base cast out; the prelude gives them the comparisons, `Hash`, `Serialize` and `Deserialize` of their base | G (2.10) |

## 2. Traits

Implicit traits (5.14) are `#[implicit]` in the prelude: **`Clone` `Debug` `Hash` `PartialEq` `Eq`**, and for `distinct` types only (`#[implicit(distinct)]`) **`PartialOrd` `Ord`**. Only `std` may use the attribute.
`.copy` (O13, 5.6) is the surface of `Clone` and `AutoClone`; there is no `.clone()` method.

| trait | members | notes |
|---|---|---|
| `Clone` | `copy`-able: `cloneInto`-free, `.copy` only | implicit |
| `AutoClone` | marker, `trait AutoClone: Clone {}` (Rust's `Copy`): `.copy` is a bit copy, moves become copies | explicit, never implicit (5.14) |
| `Debug` | `debug(&this, f &mut Formatter&) Res<none, FmtError>` | implicit; `{x:?}`; `#[debug("***")]` replaces the text of a field, variant or type (5.14) |
| `Display` | `fmt(&this, f &mut Formatter&) Res<none, FmtError>`; provides `displayStr(&this) str`, which panics when `fmt` fails | explicit; `#[display(f"..")]` derives it (reflection, `it` = the value); an `as &str` enum is `Display` (2.7) |
| `Error` | `Display + Debug`; `Variant(#[from] T)` attribute gives `From<T>` | D; explicit |
| `PartialEq` `Eq` `Hash` | as Rust | implicit, dependents rule (5.14) |
| `PartialOrd` `Ord` | as Rust | implicit for `distinct` types whose base has them; explicit for structs and enums: `impl(PartialOrd, Ord) {}` (5.14) |
| `Serialize` `Deserialize` | not in the prelude: the crate `serde` (SERDE.md, O183) | explicit: `impl(Serialize, Deserialize) {}`, with `#[skip]` (5.14) |
| `Default` | `This.()` is the default cast (2.4); `Default` is the trait that provides it | D |
| `From<T>` `Into<T>` `TryFrom<T>` | `Into` is blanket over `From`; `.into()` | D |
| `Iterator` | `type Item`, `next(&mut this) ?This.Item`, plus the adaptors below | D |
| `IntoIterator<T>` | `intoIter(this) impl Iterator<Item = T>`; implemented by arrays, `Map`, ranges, `&[..]T` | G (2.4 uses it) |
| `Len` | `len(&this) uint`; provided `isEmpty`, `isNotEmpty` | G (2.4) |
| `Index<I>` | `index(&this, i I) &This.Output`, `type Output` | D; arrays, `Map`, `str` implement it |
| enum values | `E.VARIANTS`, the value cast `T.(e)` and `E.tryFrom(v)` of an `as T` enum without payloads (no trait: generated per enum) | G (2.7) |
| `BitFlags` | implemented by `#[bitflags]` only (a hand-written impl is `ManualBitFlags`) | G (2.8) |
| `Fn(A) R`, `FnMut`, `FnOnce` | closure traits | G (3.2) |
| `async Fn(A) R`, `async FnMut`, `async FnOnce` | async closures and async function values; `R` is the awaited result | G (5.22) |
| `IntoFuture<T>` | implemented by every `Future<T>` and every `async FnOnce() T`; what `timeout`, `race` and friends take | G (5.22) |
| `Add Sub Mul Div Rem BitAnd BitOr BitXor Shl Shr Pow` | `type Output`; `add(this, rhs R) Output`, ..; `R` defaults to `This` | D (5.15) |
| `Neg` `Not` | `neg(this)`, `not(this)` | D (5.15) |
| `AddAssign` .. `ShrAssign` | `addAssign(&mut this, rhs R)`; `+=` falls back to `Add` | D (5.15) |
| `IndexMut<I>` | `indexMut(&mut this, i I) &mut This.Output` | D (5.15) |
| `Deref` `DerefMut` | `deref(&this) &This.Target`; `*x` and auto-deref of fields/methods, no argument coercion | D (5.15) |
| `Sized` | automatic marker: every type but `str..`, `[..]T` and `dyn Trait`; type parameters require it unless `T: ?Sized`; `where This: Sized` (5.18) | D (O64) |
| `Static` | `trait Static: Sync {}` marker: a `const` of this type has one address instead of being inlined (5.19); implemented by `Atomic`, `Mutex`, `RwLock`, `OnceCell`, `Lazy` | D (O60) |
| `Send` `Sync` | automatic traits, 5.20 | D (O61) |
| `Drop` | `drop(&mut this) none`; never implicit, exclusive with `AutoClone` | D (5.16) |

## 3. Functions and constants

| | meaning | status |
|---|---|---|
| `dbg(value T) T`, `dbg()` | `#[track]`; prints `[file:line:col] expr = value` to stderr and returns the value (5.42) | D (O95) |
| `here() Location` | the call site inside a `#[track]` function (5.34) | D (O86) |
| `embedStr(path) &'static str`, `embedBytes(path) [&'static]u8` | compile-time file embedding (PROJECT.md 5) | D (O96) |
| `panic(msg impl Display) never` | abort with a message | D (decided, O49) |
| `unreachable(message impl Display = ..) never` | `panic`, with the message or "entered unreachable code" (O180) | D |
| `todo() never`, `todo(msg impl Display) never` | marks unfinished code (Rust's `todo!`): in a **debug** build it panics with `not yet implemented` (and the message) when reached; in a **release** build any `todo` call that is still in the program is the compile fault `TodoInRelease`, so unfinished code cannot ship. Like `never`, it type-checks anywhere | D (decided) |
| `assert(cond bool)`, `assertEq(a, b)`, `assertNe(a, b)` | **test files only** (using them elsewhere is `TestItemInNormalCode`, O34); `assertEq` and `assertNe` are `<L: PartialEq<R> + Debug, R: Debug = L>` (O180) | D (decided) |
| `debugAssert(cond bool)`, `debugAssertEq(a, b)`, `debugAssertNe(a, b)` | allowed everywhere, checked in debug builds only, no-ops in release | D (decided) |
| `print(value impl Display)`, `println(value impl Display = "")` | stdout; a `str`, `&str` or any `Display` value (no `&` needed for an owned string); `println()` alone writes a newline | D |
| `new(v T) *T` | puts a value on the heap (`alloc` level, 5.32); `*T` is the owned heap pointer (there is no `Box`). Not a keyword; arrays are built with the array cast (`[dyn]T.[..]`, 2.4) | G (O120) |
| `unsafe zeroed<T>() T` | a value whose bytes are all zero (`core`); primitives use their default cast `T.()` | G (5.12) |
| `drop(value T)`, `forget(value T)`, `onExit(f Fn() none) Guard` | end a value's life early; leak it; run `f` when the guard drops (no `defer` statement, 5.16) | D (O56) |
| `replace(&mut place T, value T) T`, `swap(&mut a T, &mut b T)`, `take(&mut place T) T` | memory helpers (`take` needs `Default`) | D (O54) |
| `constPanic(msg) never` | stop compilation with `msg` where compile-time code reaches it (fault `ConstPanic`) | G (5.13) |

## 4. Methods that the mocks call

Only what the miniLang and comptime projects use today; every container follows Rust's naming unless noted.

**Arrays** (`[]T`, `[dyn]T`, `[&]T`, `[..]T`), written once on `[..]T` (O181): `len`, `get(i) ?&T`, `iter() impl Iterator<Item = &T>`, `[i]` and `[a..b]` indexing, `join(sep &str) str` for text elements, `first`, `last`.
`[dyn]T` adds `push(x T)`, `pop() ?T`, `intoBoxed() []T`, `insert`, `remove`, `removeFirst() T`, `isEmpty()`, `clear`; `[]T` adds `intoDyn() [dyn]T`. A `[dyn]T` is made with `[dyn]T.()` (default cast) or `[dyn]T.[..]` (2.4).

**Iterators:** adaptors are **lazy** (`map(Fn(A) B)`, `filter`, `zip(other)`, `enumerate`, `take`, `skip`), consumers are **eager** (`find(Fn(&A) bool) ?A`, `fold`, `collect()` into any type with the array cast (2.4), `toDynArray()` and `toArray()` that name the type, `join(sep &str)` for text items, `min`, `max`, `count`, `all`, `any`). A closure passed to an adaptor may borrow from its scope like any closure; the borrow checker keeps the iterator from outliving the borrow.

**`?T`:** `map`, `unwrapOr`, `isSome`, `isNone`, `take(&mut this) ?T` (leaves `None` behind), `okOr(err E) Res<T, E>`; unwrapping uses variant access (5.8), `is` (5.6) and `.else{}`, never `if let`.
**`Res<T, E>`:** `map`, `mapErr` (spelled `->Err{..}`, 5.8), `isOk`, `isErr`, postfix `?` (5.9).

**`str` / `&str`:** compare with each other in both directions (`str: PartialEq<&str>` and back, O180); `len()` (bytes), `chars() impl Iterator<Item = char>`, `str.fromChars(chars [&]char) str`, `str.fromUtf8(bytes [&]u8) ?&str` (checks, does not copy), `bytes()`, `contains`, `startsWith`, `split`, `trim`, `copy` (owned, O45), `[a..b]` slice, `==` against `&str`.
`f64.NAN`/`INF`/`NEG_INF`/`EPSILON`, `int.MAX`/`MIN`, `a.totalCmp(b)`, `f64.total(x) Total<f64>` (5.33). `f64.parse(text &str) Res<f64, ParseError>` and the same for every number type (`T.parse`). `char` methods: `isDigit`, `isAlpha`, `toUpper`, `toLower`.
**Numbers:** `min`, `max`, `abs`, `pow`, `root(n)`, `sqrt`, `floor`, `ceil` on floats; `abs`, `min`, `max`, `pow`, `root(n)` on integers (there is no root operator, O123); `.copy` is a no-op bit copy. `abs(this)` is on the signed integers and the floats only; `unsignedAbs(this)`, on the signed integers, gives the unsigned type and so never overflows; `min(this, other)` and `max(this, other)` of floats give the one that is not `NaN`. The traits `MaxValue` and `MinValue` are in the prelude, so `u8.MAX` needs no import.
**Overflow** (`std.num`, O171): `enum Overflowing<T>(Ok(T), Overflow(T), Underflow(T))` with `ok(this) ?T`; the traits `OverflowingAdd`, `CheckedAdd`, `WrappingAdd`, `SaturatingAdd`, and the same for `Sub` and `Mul`. The `Overflowing` one provides the other three. The traits are in the prelude, so `a.checkedAdd(b)` needs no import; the enum is imported where it is named.

**`Map<K, V>`:** `Map.()`, `insert(k, v) ?V`, `get(&this, key &K..) ?&V`, `getMut(&mut this, key &K..) ?&mut V`, `contains(&this, key &K..) bool`, `remove(&mut this, key &K..) ?V` (a view of a key, so `names.get("a")` works for `str` keys, GRAMMAR 3.3, O188), `len`, `iter`, `keys`, `values`; `[k]` indexing panics on a missing key.
**`TypeInfo`:** `name() str`, `isEnum()`, `fields() [&]FieldInfo`, `variants() [&]VariantInfo`, `fieldNames()`, `variantNames()`, `attrs.attr(name) ?&AttrInfo`, `attrs.skips(Trait)`, `construct(slots)`, `This.type` (5.13); `fullName() str`; on a `FieldInfo`, `field.get(value)` reads the field (O164).

## 5. Decisions taken for this list

1. **Never type:** `never`, a primitive (1, 3). `constPanic(msg)` and `panic` return it.
2. **`Display.displayStr()`** returns `str`, the text `Display` writes (O185); there is no `toString` (O45).
3. **Maps:** `Map`/`Set` are hash-ordered; `DenseMap` (index-keyed) and `SortedMap`/`SortedSet` (sorted) are also in the prelude.
4. **Iterators:** lazy adaptors, eager consumers (section 4).
5. **Indexing:** `a[i]` and `a[x..y]` out of range panic; `get(i)` / `get(x..y)` is the checked form returning `?`.
6. **Test names:** `assert`, `assertEq`, `assertNe`, `#[test]`, `#[shouldPanic]` are test-file-only; `debugAssert*` works everywhere.

## 6. Serialization and parse errors (draft)

### 6.1 `Serialize` / `Deserialize`

The data-format-agnostic framework (the sol counterpart of serde: data model, `Serializer`, `Deserializer`, `Visitor`, reflection-generated impls) is drafted in **`SERDE.md`**
for a crate `serde` of its own, outside `std`, as in Rust (O183): neither the prelude nor `std` names `Serialize`, `Deserialize`, `SerError` or `DeError`. It waits until
the compiler in sol has dependencies.

### 6.2 `ParseError`

The error of every `T.parse(text &str)` on a number, `bool` or `char`.

```
pub enum ParseError(
    #[display("cannot parse a value from an empty string")]
    Empty,
    #[display(f"invalid digit '{it.found}' at position {it.index}")]
    InvalidDigit(index uint, found char),
    #[display("number too large for the type")]
    Overflow,
    #[display("number too small for the type")]
    Underflow,
    #[display(f"expected {it}")]
    Invalid(&'static str),                                              // `bool` ("true or false"), `char` ("exactly one character"), a float without digits
)::{
    impl(Display, Error) {}
}
```

`it.found` and `it.index` in a `#[display]` argument read the variant payload (5.13); `ParseError` is `Clone`, `Eq`, `Hash` and so on through the implicit traits, and it is cheap to copy
(no heap data), so it is `AutoClone`: `impl AutoClone{}` is added in the block above in the real prelude.

## 7. Still open

- Serialization questions are in `SERDE.md` section 7, parked with the crate `serde` (O183).

## 8. The standard library packages

Names in sections 1 to 4 are in the **prelude** (every file sees them without `import`). Everything else is a package of the crate `std`, imported with `import std.fs.Path` (2.1). This is the list; contents are drafted when a mock needs them.

| package | holds |
|---|---|
| `std.ops` | the operator traits of 5.15 (`Add`, `Index`, `Deref`, `Drop`, ..); also in the prelude |
| `std.cmp` | `Ordering` (`Less`, `Equal`, `Greater`), `min`, `max`, `clamp`, `Reverse<T>` |
| `std.convert` | `From`, `Into`, `TryFrom` (no `AsRef`: no hidden conversions, O45) |
| `std.fmt` | `Formatter`, `Sink` (`write`, provided `writeChar(&mut this, ch char) Res<none, FmtError>` (O174) and `writeFmt(&mut this, args FmtArgs&) Res<none, FmtError>`), `FmtArgs&` (the type of `fstr".."`, O163), `FormatSpec`, `Align`, `LowerHex` .. (5.1) |
| `std.mem` | `transmute`, `zeroed`, `replace`, `swap`, `take`, `drop`, `forget`, `sizeOf<T>()`, `alignOf<T>()`; also in the prelude (O54) |
| `std.iter` | `Iterator`, adaptors, `fromFn`, `unfold`, `repeatWith`, `empty`, `chain`, `once`, `repeat`, `zip`, `successors` |
| `std.collections` | `Map`, `Set`, `DenseMap`, `SortedMap`, `SortedSet`, `Deque` (ring buffer), `Heap<T: Ord>` |
| `std.str`, `std.char` | text helpers (`split`, `trim`, `find`, `replace`, `parse`), char classes and conversions |
| `std.math` | `PI`, `E`, `sqrt`, `sin`, `cos`, `pow`, `ln`, `floor`, `ceil`, `abs`, `hypot` .. |
| `std.fs`, `std.path` | the capability `Fs` (GRAMMAR 11): `readToStr`, `readBytes`, `write`, `createDir`, `readDir`, `remove`, `exists`, `open` giving a `File`; `Path` (owned) and `&Path` (borrowed), as `str` and `&str`, and `PathBuilder`, as `StringBuilder`: `PathBuilder.()` is empty, `push(part)` adds a part with the separator, and `.build()` or `Path.(builder)` gives a `Path` (O186). No narrowing yet (`Dir` waits, 11.2) |
| `std.io` | `Read`, `Write`, `BufRead`, the capability `Stdin`, `stdout()` and `stderr()` (ambient), `IoError` |
| `std.env` | `args() Args`, an `Iterator<Item = str>`, the program's name first (ambient); the capability `Env`: `var(name) ?str`, `currentDir()` |
| `std.process` | `exit(code int) never` (ambient); the capability `Process`: `Command`, `run`. A started program is outside the model: `&Process` reaches everything (11.1) |
| `std.time` | the capability `Clock` (`now`); `Duration`, `Instant`, `SystemTime` |
| `std.net`, `std.random` | the capabilities `Net` and `Rng` |
| `std.test` | `TestControl` (11.5): `advance(d)`, `setStdin(text)`, `setVar(name, value)` on the test backends |
| `std.thread`, `std.sync`, `std.cell` | 5.20: `start`, `scope`, `Arc`, `Mutex`, `RwLock`, `Atomic`, `Order`, `fence`, `ThreadLocal`, `channel`, `Cell`, `RefCell`, `OnceCell`, `Lazy`, `Once`; the aliases `RcMut` (`std.cell`), `ArcMut` and `ArcRw` (`std.sync`) with their casts `ArcMut.(v)` (O187) |
| `std.ffi` | `Ptr`, `PtrMut` (re-exports of `std.ptr`), `CStr` (owned; `&CStr` is one pointer, and `c".."` is a `&'static CStr`), and the C types `CChar CSChar CUChar CShort CUShort CInt CUInt CLong CULong CLongLong CULongLong CSize CSSize CWChar CVoid` (5.21, O149) |
| `std.any` | `Any`, `TypeId`, `typeId<T>()`, `typeName<T>()` (5.35) |
| `std.ptr` | `Ptr<T>`, `PtrMut<T>` and their methods (5.31) |
| `std.panic` | `Location`, `here()`, `#[track]` support, `catch`, `setHook`, `takeHook`, `AssertUnwindSafe`, `UnwindSafe` (5.30) |
| `std.alloc` | `Allocator`, `Layout`, `AllocError`, `setOomHook`, `#[globalAllocator]` (5.32) |
| `std.text` | `graphemes()` and Unicode helpers (5.24) |
| `std.task` | 5.22: `Future<T>`, `Poll<T>`, `Task<T>`, `PanicInfo` (from `std.error`; `isCancelled()`), `IntoFuture<T>`, `sleep(d Duration)`, `timeout(limit Duration, f impl IntoFuture<T>) Res<T, Elapsed>`, `race(a, b) Either<A, B>` (both `impl IntoFuture`; the loser is dropped), `enum Either<A, B>(Left(A), Right(B))`, `oneshot<T>()`, async `channel`/`boundedChannel`, the built-in runtime |
| `std.test` | `Bencher`, test helpers other than the prelude's asserts |
| `std.error` | `Error`, `PanicInfo`, `Backtrace` |

No random numbers, networking, regular expressions or date/time calendars in `std` for now: they are ordinary crates.
