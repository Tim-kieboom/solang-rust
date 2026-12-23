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
| a plain value (copy-on-write arrays, `str`) by value into sol | `Sol.(v)`: always succeeds, O(1) when the buffer is unique, a copy when shared |
| a shared object by value into sol | `Sol.(o)`: `o` and every shared object it reaches must be provably unique in this function (`NotProvablyUnique`), else `Sol.tryFrom(o) Res<Sol<T>, NotUnique>` |
| a sol return value into gol | converted to gol layouts (an owned `[dyn]T` becomes a copy-on-write buffer) |
| a sol view returned into gol (`parse(&text) [dyn]Line&`) | a **local** value: gol checks inside the function that the source is not changed or dropped while the view is used (`SourceChangedWhileViewed`), and the view may not escape (`RefEscapes`) |
| shared objects inside slices passed to sol | allowed: they are plain sol `Rc` values, and sol code that keeps one keeps a count, which the collector respects |
| sol importing a gol package | sees the lowered types (section 9): a gol `pub` API is ordinary sol |

```
import crate.fast.{parseLines, summarize}

report(body str) Summary {
    lines := parseLines(&body)       // sol views into `body`: local to this function
    summarize(&lines)                // `Summary` is a plain value: comes back as a gol value
}
```

## 8. Errors

gol has its own fault names, and **no gol message mentions a lifetime or a borrow**. Each one starts with the fix.
Inside `sol { }` the sol messages appear unchanged.

| fault | when | the message leads with |
|---|---|---|
| `RefEscapes` | a reference or view is returned, stored or captured | "return or store the value, or make `T` shared" |
| `SourceChangedWhileViewed` | a buffer is changed or dropped while a sol view into it is used | "finish with `lines` first, or `.copy` what you need" |
| `MutIterOverSharedField` | `&mut` iteration over a field of a shared object with plain elements | "make `Item` shared, or iterate by index" |
| `SharedReceiver` | `&this` / `&mut this` on a shared type | "write `this`" |
| `NotProvablyUnique` | `Sol.(o)` / `Sync.(o)` not provable in this function | "use `Sol.tryFrom(o)`" |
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
| `[dyn]T`, `str`, `Map<K, V>` | copy-on-write buffers: a counted header in front of contiguous elements |
| a captured `mut` variable | `Rc<Cell<T>>` / `Rc<RefCell<T>>` |
| `Fn{weak w => body}` | a closure holding `Weak<_W>` that upgrades at entry and returns `?R` |
| `Sync<T>` | `Arc<Mutex<_T>>` |
| `Sol<T>` | the sol value itself (`_T` unwrapped from its `Rc`, buffers in sol layout) |
| plain `spawn` / `spawn.parallel` | the same, sol has both (O141) |
| the cycle collector | a runtime component linked into crates that have gol packages |

## 10. Open

- The collector: trial deletion (Python) or ORC's cycle candidates, and when it runs.
- The copy-on-write buffer layout, and whether a sol `[dyn]T` returned into gol can be adopted without a copy (a header
  allocated in front of an existing `Vec` is not possible, a separate header is one more indirection).
- `Sync<T>`: whether a method call on a `Sync` object locks for the whole call (and can deadlock on `a.transfer(a)`) or per access.
- Generic gol code: monomorphised for gol layouts; whether a generic gol function can be called from sol with sol layouts.
- Tooling: `gol explain` listing every place the compiler boxed, copied a buffer or inserted a run-time check.

## 11. Decisions (grill session, 2026-12-21)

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
- **G18** (from the `testMol/gol` sample) A string literal is a `str` in gol; closure fields are left out of the `DropInCycle` type check,
  because a stored closure is checked by its actual captures.
- **G19** The way into sol is spelled `sol { }`, `Sol<T>`, `Sol.(o)` and `Sol.tryFrom(o)` (was `strict { }` and `Strict<T>`), so `strict` means only the strictness levels; `sol` is a gol keyword (6).
