# gol

gol is the reference-counted sibling of sol. It shares sol's syntax core (GRAMMAR.md) and its library, but replaces
borrow checking with **value semantics and reference types**, the split Swift makes between `struct` and `class`.
A gol programmer never writes a lifetime, never sees a move error for an ordinary value, and reaches for sol
(`.sol` packages, `sol { }` blocks) only where speed matters.

Status: designed in one grill session (2026-12-21), nothing implemented. Every gol feature is defined by its
**lowering to sol** (section 9): gol is a front end over the sol compiler, not a second backend.

## 1. Siblings, not a superset

- A crate holds **packages** (folders, GRAMMAR 2). A package is either all `.sol` files or all `.gol` files (`MixedPackage`);
  the crate root is `src/main.sol` / `src/lib.sol` or `src/main.gol` / `src/lib.gol`. One `Sol.toml` describes the crate.
- Each package is compiled in its own mode. They meet at package boundaries, where values are converted (section 7).
- Imports, visibility (package default, `pub(crate)`, `pub`), generics, traits, enums, variant chains, casts, limited types,
  `async` and the error model (`Res`, `?`, `#[pass]`) are **sol's, unchanged**.
- What gol adds: `shared struct` / `shared enum`, `weak` fields, weak captures `Fn{weak x => ..}`, `same()`, `Sync<T>`,
  `Sol<T>` and `sol { }`. What gol removes: lifetimes, view types (`Lexer&`), and the borrow errors of plain values.
- sol code can be pasted into a `sol { }` block unchanged and means what it means in sol.

## 2. Values

A plain `struct` or `enum` is a **value**, as in sol, but gol **copies** where sol would report a use after move.

```
struct Point(x f64, y f64)
struct Scene(name str, points [dyn]Point)

a := loadScene()
b := a                    // a copy: `a` stays usable (sol: a move)
b.name = "copy"           // changes `b` only
render(a)
```

- **Arrays and text are copy-on-write.** In gol, `[dyn]T`, `[]T`, `str` and `Map`/`Set` are counted buffers: a copy is O(1),
  and a write to a shared buffer copies it first. So value-style code is as cheap as in Swift.
- **A string literal is a `str`**, a copy-on-write buffer over the static text (no allocation): `name str := "docs"`.
  sol's `&'static str` and `.copy` are not needed.
- **The compiler moves on last use.** A copy whose source is not used again is a move; this changes cost, never meaning.
- **`#[!Copy]` types keep sol's move rule** (a `File`, a lock guard): using one after a move is `UsedAfterMove`, because
  copying it is not allowed at all.
- **References are local.** `&x` and `&mut x` exist (parameters, slices, `for x in &items`), but a reference may not be
  returned, stored in a field or captured by a closure (`RefEscapes`, hint: return or store the value, or make the type `shared`).
  So gol never needs a lifetime: nothing borrowed outlives the function that borrowed it.
- **A reference into a container is a snapshot.** `first := &items[0]` holds a share of the buffer; a later
  `items.push(..)` copies the buffer, and `first` keeps seeing the element as it was (never a dangling pointer, never a panic).

## 3. Reference types: `shared`

```
shared struct Account(email str, balance int, sites [dyn]Site)
shared struct Site(name str, account weak Account)
```

- A `shared` type is a **reference type by declaration**, like a Swift `class`: every value of it is a handle to one object,
  and copying the handle shares the object. `[dyn]Site` is an array of handles.
- **Identity.** `==` compares values (it needs `Eq`); `a.same(b)` compares identity and exists only on `shared` types.
  `.copy` makes a new object with the same field values (shallow: shared fields still point to the same objects).
- **Field access is per field, per access** (Swift's exclusivity). Every read or write of a field is its own short access,
  so `a.transfer(a, 10)` works: the two updates of `a.balance` happen one after the other.
- **Methods** on a shared type take `this` (a handle), never `&this` or `&mut this` (`SharedReceiver`, hint: write `this`).
  In an impl of a trait whose method takes `&this` or `&mut this` (`Display`, `Iterator.next`, `Hash`, `Drop`, ..), the shared type also writes `this`: the handle satisfies both (G23).
- **`&mut` to a field held for a call** (`swap(&mut a.x, &mut b.x)`) is one access for the whole call; a second access to that field of that object meanwhile is `SimultaneousAccess` (G24).
- An access that stays open across other code (`for item in &mut this.items { .. }`) conflicts with a second access to the
  same field inside it. The one compile-time rule: **`&mut` iteration over a field of a shared object is only allowed when
  the elements are `shared` themselves** (`MutIterOverSharedField`, hint: make the element type shared, or iterate by index).
  `&` iteration reads a snapshot and is always allowed.
- **Cycles** are collected: a cycle collector (Nim's ORC, Python's `gc`) scans only the shared types that can form a cycle,
  which the compiler knows from the field types. A type that cannot reach itself through non-`weak` shared fields pays nothing.
- **`weak` fields** are the opt-in for deterministic freeing: `account weak Account` does not keep the account alive;
  reading it gives `?Account`, writing it takes an `Account`.
- **`Drop` stays deterministic.** A shared type that can reach a type with `Drop` may not be able to form a cycle
  (`DropInCycle`, hint: make one link `weak`). So the collector only ever frees memory, never runs user code, and files,
  sockets and locks are released the moment their last handle goes. Closure fields do not count here: a stored closure is checked
  by its actual captures where it is stored (section 4).

## 4. Closures

- A closure captures a plain value **by copy** and a shared object **by handle**.
- A captured **`mut` variable is boxed** (Swift): the closure and the enclosing scope see one variable, so
  `items.forEach(Fn{ count += 1 })` and a stored callback both update `count`. When the compiler sees that the closure does
  not outlive the call, the box stays on the stack; that changes cost, not meaning.
- **Weak captures** break cycles through callbacks: `Fn{weak w => w.redraw()}`, with captures before parameters
  (`Fn{weak w, item => w.show(item)}`). On entry the closure upgrades every weak capture once; if one is gone, the body
  does not run and the closure returns `.None`, otherwise the captures are plain handles for the whole call (Swift's
  `guard let self`). So its result type is `?R`.
- A `Fn(..) ?none` is accepted wherever a `Fn(..)` is expected (the result is discarded either way), so callback types stay `Fn()`.
- Storing a closure in a field is checked like any cycle: a closure that **strongly** captures an object that can reach
  that field is `StrongCaptureCycle` (hint: capture it weakly). The check uses the closure's actual captures where it is stored.

## 5. Threads and async

- **`async` is sol's (GRAMMAR 5.22, O141).** `async` functions, `.await`, `task { }`, `task.blocking { }`. A plain
  `spawn { }` interleaves with the task on one thread, so shared objects and boxed captures need no thread safety.
  `spawn.parallel { }` runs on a worker thread and needs `Send` / `Sync`, exactly as in sol.
- **`Sync<T>`** is how a shared object crosses threads: `Sync.(x)` **consumes** `x` and lowers to `Arc<Mutex<..>>`.
  Copying a `Sync<T>` copies the handle (an `Arc`), so it can be handed to several workers. Every field access through it locks for that access; a multi-step update is one lock: `c.lock(Fn{s => s.hits += 1; s.total += 1})`.
- `Sync.(x)` requires that nothing else holds `x` or any shared object it reaches. That is checked **in this function's body
  only** (`x` was created here and not passed anywhere); otherwise it is `NotProvablyUnique` with the hint
  `Sync.tryFrom(x)`, which checks the counts at run time and gives `Res<Sync<T>, NotUnique>`.
- Plain values (copy-on-write buffers included) are `Send` when unique; moving one into `spawn.parallel` converts it as
  `Sol.(..)` does (section 7).

## 6. `sol { }`: sol inside gol

```
countWords(text str) uint {
    sol {
        mut n := 0
        for word in text.split(' ') { if !word.isEmpty() { n += 1 } }      // sol: views into `text`, no copies
        n
    }
}
```

- A `sol { }` block is **sol code** in a gol function: sol's rules, sol's layouts, sol's error messages.
- **`sol` is a keyword in gol** (not in sol), and `Sol<T>` is a gol prelude type: the block and the type name the language they hold. The word `strict` belongs only to the
  strictness levels (GRAMMAR 12), which gol shares.
- It sees every gol local and behaves like an **inline sol function** called with them: the boundary rules of section 7
  apply to each local it uses, and its value comes back to gol like a sol return value.

## 7. The boundary

| crossing | rule |
|---|---|
| `&x`, `&mut x` to a sol slice or reference | free: a copy-on-write buffer stores its elements contiguously, a slice is a pointer and a length. `&mut` makes the buffer unique first (a copy only if shared). |
| a plain value (copy-on-write arrays, `str`) by value into sol | `Sol.(v)`: always succeeds; O(1) when the count is 1 (the sol value is taken out of its `Rc`), a copy when shared |
| a shared object by value into sol | `Sol.(o)`: `o` and every shared object it reaches must be provably unique in this function (`NotProvablyUnique`), else `Sol.tryFrom(o) Res<Sol<T>, NotUnique>` |
| `Sol<T>` in a call to sol | a sol parameter `x T` (by value) takes a `Sol<T>` as is, no cast; a sol result of type `T` stays a `Sol<T>` when the expected type says so (`fast Sol<Account> := tune(fast)`), and otherwise becomes a gol value as in the next row. So a chain of sol calls stays in sol form with no `Rc` made and dropped between them (G25). gol functions may also take and return `Sol<T>` |
| a `Sol<T>` held in gol back to a gol value | the cast `T.(s)`: always succeeds, O(1): the sol value is wrapped in a fresh `Rc` with count 1, never copied (G22) |
| a sol return value into gol | O(1): an owned `[dyn]T`, `str` or map is wrapped in a fresh `Rc` with count 1, never copied (G20) |
| a sol view returned into gol (`parse(&text) [dyn]Line&`, `m.get(k) ?&V`, `first()`, `split(..)`) | a view while it can be one; **copied when needed** (G21): if it is used after its source changes or drops, or it escapes (returned, stored, captured), the compiler takes a copy where the view is made. A copy is a count bump for a buffer (G20) or a bit copy. Only a view of a `#[!Copy]` value keeps the faults `SourceChangedWhileViewed` and `RefEscapes` |
| a sol **view type** returned into gol (sol's `Lexer&`, written `Lexer` in gol) that escapes (stored, returned, captured) | it holds a share of each source it points into (G26): a buffer's count (G20), a shared object's handle; a plain source that is neither is copied into a counted box first (as a boxed capture, G13). A later change to the source copies the source's buffer, so the view keeps the old contents, as G2's snapshots. A `#[!Copy]` source keeps `RefEscapes` |
| shared objects inside slices passed to sol | allowed: they are plain sol `Rc` values, and sol code that keeps one keeps a count, which the collector respects |
| sol importing a gol package | sees the lowered types (section 9): a gol `pub` API is ordinary sol |

```
fast := Sol.(account)                  // gol → sol once
tuned Sol<Account> := tune(fast)       // sol `tune(a Account) Account`: a `Sol<Account>` goes in as is, and the expected type keeps the result in sol form
checked Sol<Account> := audit(tuned)   // no `Rc` made or dropped between the calls
account = Account.(checked)            // back to gol once (G22); `account = audit(tuned)` would do the same in one step
```

```
import crate.fast.{parseLines, summarize}

report(body str) Summary {
    lines := parseLines(&body)       // sol views into `body`: views while they can be, copied if needed (G21)
    summarize(&lines)                // `Summary` is a plain value: comes back as a gol value
}
```

## 8. Errors

gol has its own fault names, and **no gol message mentions a lifetime or a borrow**. Each one starts with the fix.
Inside `sol { }` the sol messages appear unchanged.

| fault | when | the message leads with |
|---|---|---|
| `RefEscapes` | a `&x` parameter or reference, or a view of a `#[!Copy]` value, is returned, stored or captured (other sol views are copied, G21; sol view types hold a share of their source, G26) | "return or store the value, or make `T` shared" |
| `SourceChangedWhileViewed` | a buffer is changed or dropped while a sol view of a `#[!Copy]` value in it is used (other views are copied, G21) | "finish with `lines` first, or `.copy` what you need" |
| `MutIterOverSharedField` | `&mut` iteration over a field of a shared object with plain elements | "make `Item` shared, or iterate by index" |
| `SharedReceiver` | `&this` / `&mut this` on a shared type | "write `this`" |
| `NotProvablyUnique` | `Sol.(o)` / `Sync.(o)` not provable in this function | "use `Sol.tryFrom(o)`" |
| `SimultaneousAccess` | a second access to a shared object's field while a `&mut` to it is held for a call; a compile fault when the compiler sees both (`swap(&mut a.x, &mut a.x)`), else a panic (G24) | "use two variables, or `take` the value first" |
| `DropInCycle` | a shared type with `Drop` that can form a cycle | "make one link `weak`" |
| `StrongCaptureCycle` | a stored closure strongly captures an object that reaches the field | "capture it weakly: `Fn{weak w => ..}`" |
| `NotSync` | a `spawn.parallel` shares a value that is not `Sync` | "use `spawn`, or wrap it with `Sync.(..)`" |
| `UsedAfterMove` | a `#[!Copy]` value used after a move | "this type cannot be copied: pass `&x`, or don't use it after this line" |
| `MixedPackage` | `.sol` and `.gol` files in one package | "move the sol files into a package of their own" |

## 9. Lowering to sol

| gol | sol |
|---|---|
| `shared struct Item(a A, b B)` | `struct _Item(a Cell<A>, b Cell<B>)` (a `RefCell` for non-`Copy` fields) and `type Item := distinct Rc<_Item>` |
| `weak Item` field | `Weak<_Item>` |
| `[dyn]T`, `str`, `Map<K, V>` (and `Set`, `StringBuilder`, every std collection) | `Rc<[dyn]T>`, `Rc<str>`, `Rc<Map<K, V>>`: sol's own value behind a count; a write first makes it unique (a copy only if shared), as Rust's `Rc::make_mut` (G20) |
| a captured `mut` variable | `Rc<Cell<T>>` / `Rc<RefCell<T>>` |
| `Fn{weak w => body}` | a closure holding `Weak<_W>` that upgrades at entry and returns `?R` |
| `Sync<T>` | `Arc<Mutex<_T>>` |
| `Sol<T>` | the sol value itself (`_T` unwrapped from its `Rc`, buffers in sol layout) |
| plain `spawn` / `spawn.parallel` | the same, sol has both (O141) |
| the cycle collector | a runtime component linked into crates that have gol packages |

## 10. Sol crates from gol

**Goal: every sol crate is usable from gol**, so the two languages share one ecosystem. Nothing is written twice: a gol program
imports `std` and any sol crate directly, and the boundary rules of section 7 apply at each call. Checked against `std` first (docs/PRELUDE.md 8): with G20 to G24 every part of it crosses, except the `unsafe` parts, which stay in sol by design.

| part of `std` | status |
|---|---|
| primitives, `?T`, `Res`, ranges, `Tag`, `Flags`, limited types; `std.cmp`, `std.math`, `std.char`, `T.parse`, `std.time`, `std.env`, `std.process`, `std.task`, `print`, `panic` | crosses as is: plain values in and out |
| anything taking a slice (`[&]T`, `&str`) | crosses as is (G14) |
| closures passed to std (`map`, `filter`, `fold`, sorting) | crosses as is: a gol closure lowers to a sol closure (9) |
| owned containers in and out (`[dyn]T`, `str`, `Map`, `Set`, `StringBuilder`, `std.collections`) | O(1) both ways (G20) |
| traits with `&this` / `&mut this` (`Display`, `Debug`, `Hash`, `Eq`, `Ord`, `Iterator.next`, `Drop`, `Serialize`) implemented by a `shared` type | the impl writes `this`; the handle satisfies `&this` and `&mut this` (G23) |
| returned views (`Map.get(k) ?&V`, `first`, `last`, `split`, `iter()`, lazy adaptors) | copied when needed (G21); an iterator that escapes holds a share of its buffer instead, a snapshot as in G2 |
| (other crates) view types such as sol's `Lexer&`, `Parser&` | named `Lexer`, `Parser` in gol and stored or returned freely: they hold a share of their sources (G26) |
| `&mut` helpers (`swap`, `replace`, `take`, `?T.take`) on a buffer or a shared object's field | a buffer is made unique first (G14); a field is one access held for the call (G24) |
| `std.ptr`, `std.alloc`, `std.ffi`, `transmute`, `zeroed`, `#[globalAllocator]` | sol only, by design: they need `unsafe`; gol reaches them through a sol package |
| `std.cell`, `Arc`, `Mutex` | usable, but `shared` and `Sync<T>` cover them in gol |

## 11. Open

- The collector: trial deletion (Python) or ORC's cycle candidates, and when it runs.
- `Sync<T>`: whether a method call on a `Sync` object locks for the whole call (and can deadlock on `a.transfer(a)`) or per access.
- Generic gol code: monomorphised for gol layouts; whether a generic gol function can be called from sol with sol layouts.
- Tooling: `gol explain` listing every place the compiler boxed, copied a buffer or inserted a run-time check.

## 12. Decisions (grill session, 2026-12-21)

- **G1** gol is defined by its lowering to sol; `shared struct T` is `distinct Rc<_T>`.
- **G2** References into containers are copy-on-write snapshots.
- **G3** Reference types are chosen per declaration (`shared struct`), like a Swift `class`.
- **G4** Field access on shared objects is per field, per access.
- **G5** `&` iteration reads a snapshot; `&mut` iteration over a shared object's field needs shared elements.
- **G6** `Sync.(x)` consumes, checked at compile time in the function body only; `Sync.tryFrom` / `Sol.tryFrom` check at run time.
  `Sol<T>` and `sol { }` are the way into sol. Casts are written `T.(x)`, as everywhere in sol.
- **G7** Cycles: collector by default, `weak` as the opt-in.
- **G8** Plain values copy (Swift's struct/class split); references do not escape their function.
- **G9** `[dyn]T`, `str` and maps are copy-on-write buffers in gol.
- **G10** sol and gol are siblings that share a syntax core; a package is one or the other.
- **G11** `==` compares values, `same()` compares identity.
- **G12** No cycles through types with `Drop`; the hint is `weak`.
- **G13** Captured `mut` variables are boxed; weak captures `Fn{weak w => ..}` upgrade once at entry and give `?R`;
  `Fn() ?none` fits `Fn()`.
- **G14** Slices cross the boundary freely; owned values need `Sol.(..)`.
- **G15** Async is sol's; `spawn` interleaves and `spawn.parallel` is explicit, in both languages (sol O141).
- **G16** `sol { }` sees all gol locals, like an inline sol function.
- **G17** gol has its own fault names; no message mentions lifetimes or borrows.
- **G18** (from the `testSolang/gol` sample) A string literal is a `str` in gol; closure fields are left out of the `DropInCycle` type check,
  because a stored closure is checked by its actual captures.
- **G19** The way into sol is spelled `sol { }`, `Sol<T>`, `Sol.(o)` and `Sol.tryFrom(o)` (was `strict { }` and `Strict<T>`), so `strict` means only the strictness levels; `sol` is a gol keyword (6).
- **G20** A gol copy-on-write buffer is sol's own value behind an `Rc` (`Rc<[dyn]T>`, `Rc<str>`, `Rc<Map<K, V>>`), not a layout of its own. Sol pays nothing; a sol value returned into gol is adopted in O(1); a unique one goes back in O(1). The price is one more pointer hop on gol element access. Chosen over a counted header in every sol buffer (Swift's `Array`), which would cost every sol crate, `critical` and embedded ones included, a word per buffer. This is what keeps every sol crate usable from gol without conversion code (10).
- **G21** A sol view returned into gol (`m.get(k)`, `first()`, `split(..)`, `iter()`) is **copied when needed**: used after its source changes or drops, or escaping, it becomes a copy taken where the view is made (a count bump for a buffer, a bit copy for small values; an escaping iterator holds a share of its buffer). Only views of `#[!Copy]` values keep `SourceChangedWhileViewed` and `RefEscapes`. Chosen so `v := m.get(k)` followed by `m.insert(..)` just works, as it would in Python or Go; `gol explain` lists each inserted copy.
- **G22** A `Sol<T>` held in gol becomes a gol value again with the cast `T.(s)` (`account = Account.(fast)`): always succeeds, O(1), the value wrapped in a fresh `Rc`. A cast rather than a function, as every crossing is (G6): `Sol.(o)` in, `T.(s)` out.
- **G23** In an impl of a sol trait, a shared type writes `this`, and its handle satisfies `&this` and `&mut this` (lowered: `&Rc<_T>`, whose fields are `Cell`/`RefCell`). Each field change stays its own access (G4), so `&mut this` on a shared type does not promise that no one else changes the object during the call.
- **G24** A `&mut` to a shared object's field (`swap(&mut a.x, &mut b.x)`, `take(&mut acc.pending)`) holds that one access for the whole call, as Swift's `inout` on a class property. A second access to the same field of the same object during the call is `SimultaneousAccess`: a compile fault when visible, a panic otherwise. Other fields stay free. Chosen over copy in, copy out, which loses writes silently and cannot move a `#[!Copy]` field.
- **G25** `Sol<T>` meets sol signatures directly: a by-value parameter `x T` of a sol function takes a `Sol<T>` without a cast, and a sol result stays a `Sol<T>` when the expected type is `Sol<T>` (`fast Sol<Account> := tune(fast)`); without that, it becomes a gol value (G22). gol functions may use `Sol<T>` in their own signatures. A chain of sol calls then stays in sol form, with no `Rc` allocated and freed between calls.
- **G26** A sol view type (`Lexer&`) that escapes in gol holds a share of each source it points into, so it can be stored in a field, returned or captured. gol still has no view-type syntax: it names the type without `&` (`shared struct Session(source str, lexer Lexer)`), since in gol the value owns its share and is no longer a view. The source's later changes copy its buffer, and the view keeps seeing the old contents (G2). A source that is not a buffer or a shared object is first copied into a counted box; a `#[!Copy]` source keeps `RefEscapes`. Chosen so crates built on view-type APIs are usable from gol beyond one function; `gol explain` lists each hidden share.
