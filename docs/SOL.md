# sol, a short tour

sol is a systems language with Rust's memory model and its own, quieter syntax. Values have one owner, references are
borrow-checked, and there is no garbage collector. If you know Rust, you already know what sol *does*; this page is about
how it *reads*.

sol has a sibling, **gol**, which keeps the syntax but replaces the borrow checker with reference counting (see `GOL.md`).
Every sol crate can be used from gol.

This is a guide, not the specification. `GRAMMAR.md` is the source of truth; section numbers in brackets point there.

---

## A first program

```sol
// fizzbuzz
pub main() {
    for i in 1..=15 {
        text := match (i % 3, i % 5) {
            (0, 0) => "FizzBuzz",
            (0, _) => "Fizz",
            (_, 0) => "Buzz",
            _ => "",
        }
        if text.isEmpty() { println(f"{i}") } else { println(text) }
    }
}
```

What stands out:

- **No `fn`, no `let`, no semicolons.** A function is its name, parameters and return type. A newline ends a statement.
- **`x := value`** declares; `mut x := value` declares something you may change.
- **`name type`**, not `name: type`. The colon is for named arguments and bounds only.
- **camelCase** for functions and variables, **PascalCase** for types, **UPPER_CASE** for constants.

---

## Functions

```sol
add(a int, b int) int => a + b                          // one expression: `=>`
add(a int, b int) int { return a + b }                  // a block
greet(name &str, loud bool = false) { .. }              // default parameter; no return type means `none`
largest<T: Ord>(items [&]T) ?&T { .. }                  // generics with a bound
const square(x int) int => x * x                        // can run at compile time
```

Calls can name their arguments: `greet("sol", loud: true)`. A function used as a value is just its name: `list.map(square)`.

Functions can be nested inside other functions when only one function needs a helper.

## Variables and types

```sol
count := 0                     // int: pointer-sized, like Rust's isize and Go's int
mut total u64 := 0             // explicit type between name and `:=`
name := "sol"                  // &'static str
owned := name.copy             // an owned `str`
```

| sol | Rust | Go |
|---|---|---|
| `int`, `uint` | `isize`, `usize` | `int`, `uint` (both pointer-sized) |
| `i8` .. `i64`, `u8` .. `u64` | the same | `int8` .. `int64`, `uint8` .. `uint64` |
| `i128`, `u128` | the same | none |
| `f32`, `f64` | the same | `float32`, `float64` |
| `bool` | the same | the same |
| `char` | `char` | `rune` |
| `none` | `()` | no result |
| `never` | `!` | none (a function that always panics or exits) |
| `str` / `&str` | `Box<str>` / `&str` | `string` |
| `StringBuilder` | `String` | `strings.Builder` |
| `[3]int` | `[isize; 3]` | `[3]int` |
| `[dyn]int` | `Vec<isize>` | `[]int` that you own |
| `[&]int`, `[&mut]int` | `&[isize]`, `&mut [isize]` | `[]int` handed to a function |
| `?T` | `Option<T>` | `*T` that may be `nil`, or `(T, bool)` |
| `Res<T, E>` | `Result<T, E>` | `(T, error)` |
| `*T` | `Box<T>` | `*T` (here it owns what it points at with no nil) |
| `Map<K, V>` | `HashMap<K, V>` | `map[K]V` |
| `(int, str)`, `(x int, y int)` | tuples, and named tuples | multiple results, or a small struct |

**Casts are calls on the type:** `i64.(n)` widens, and only lossless casts look like that. Anything that can lose
information says so: `u8.tryFrom(n)` gives a `?u8`, `u8.lossy(n)` keeps the low bits. There is no `as`.

---

## Structs, enums and methods

Fields are written like parameters, in parentheses. A struct literal looks like a call with named arguments.

```sol
pub struct Point(x f64, y f64)

origin := Point(x: 0.0, y: 0.0)
moved := Point(x: 1.0, ..origin)                         // struct update
```

Methods live in a **method block** attached to the type with `::`. The receiver is `this` (Rust's `self`); the type
itself is `This`.

```sol
Point::{
    pub make(x f64, y f64) This => This(x:, y:)          // `x:` alone means `x: x`
    length(&this) f64 => (this.x * this.x + this.y * this.y).sqrt()
    scale(&mut this, by f64) { this.x *= by; this.y *= by }
}
```

There are no constructors with special names; `make` is the convention, and `Type.()` is the default value.

**Enums** hold variants with or without data. A variant is written with a leading dot when the type is known.

```sol
pub enum Shape(
    Circle(radius f64),
    Rect(w f64, h f64),
    Empty,
)

s := Shape.Circle(radius: 2.0)
t Shape := .Empty                                        // the type is known, the dot is enough
```

An enum can carry a constant value per variant, which gives you string or integer enums without extra machinery:

```sol
pub enum Symbol as &str (
    Plus = "+",
    Minus = "-",
)
sym := Symbol.tryFrom("+")                               // ?Symbol
text := <&str>.(Symbol.Plus)                             // "+"
```

---

## Matching, and the short forms

`match` works as in Rust:

```sol
area := match shape {
    .Circle(radius:) => 3.14 * radius * radius,
    .Rect(w:, h:) => w * h,
    .Empty => 0.0,
}
```

`is` tests a pattern inside a condition: `if token is .Ident(name) { .. }`.

For the very common "handle one variant, keep the other" cases, sol has **variant blocks**. You name the variant to
handle, and the expression continues with whatever is left:

```sol
n := maybe.None{ 0 }                       // Option: default when None (Rust's unwrap_or)
v := result.Err{ return Err(it) }          // early exit on error; `it` is the payload
x := opt.Some{ it * 2 }.else{ 0 }          // handle both sides
opt.Some{ println(it) }                    // just do something when present
```

And `?` propagates an error, exactly as in Rust. `->Err{ .. }` changes the error type on the way:

```sol
config := read(path)->Err{ f"cannot read {path}: {it}" }?
```

---

## Control flow

```sol
if a > b { a } else { b }                  // `if` is an expression

for { .. }                                 // loop forever
for running { .. }                         // while
for item in list { .. }                    // over an iterator
for i, item in list { .. }                 // with the index
```

`break` and `continue` work as usual, also with labels.

**Limited loops** run at most `N` rounds and must say what happens when the loop wanted more:

```sol
for line in lines() limit 10_000 {
    handle(line)
} else {
    return Err(.TooLong(next: it))         // `it` is the line that got no round
}
```

The `else` runs only if there really was another round: a file with exactly 10 000 lines never reaches it. The endless
loop can give a value, from `break` or from its `else`:

```sol
port := for limit 10 {
    p := randomPort()
    if p.isFree() { break p }
} else {
    8080
}
```

This is not Python's `for .. else`: in sol, `else` belongs to `limit` and means "the limit was hit".

## Closures

A closure is `Fn{ params => body }`. With one parameter you can leave it out and use `it`:

```sol
doubled := list.iter().map(Fn{ it * 2 })
sum := list.fold(0, Fn{ acc, x => acc + x })
later := move Fn{ => counter + 1 }         // takes ownership of what it captures
```

---

## Ownership and borrowing

This is Rust's model, unchanged:

- Each value has one owner. Assigning or passing it **moves** it, unless the type is `AutoClone` (small plain types
  such as numbers).
- `&x` borrows shared, `&mut x` borrows exclusively. A borrow cannot outlive what it borrows from.
- There is no `.clone()`: a copy is always written `.copy`, so copying is visible.

**Lifetimes are rarely written.** Elision covers almost every function, including one Rust does not:
`longest(a &str, b &str) &str` just works, the result lives as long as the shorter input. When you do need a name, you
introduce it by using it, with no `<'a>` list:

```sol
first(a &'a str, b &str) &'a str => a      // the result borrows only from `a`
```

**Types that hold references** are marked once with `&` and then never need lifetime names:

```sol
struct Lexer&(src &str, pos uint)          // a "view type": it borrows its source
lex(src &str) Lexer& => Lexer(src:, pos: 0)
```

---

## Traits

```sol
pub trait Shape {
    area(&this) f64
    describe(&this) str => f"a shape of {this.area()}"      // default method
}

Circle::impl Shape {
    area(&this) f64 => 3.14 * this.radius * this.radius
}

Circle::impl Display fmt(&this, f &mut Formatter) => f.pad("circle")   // one-method impl on one line
```

Generic bounds read as in Rust: `<T: Display + Ord>` or `where T: Display`. Trait objects are `dyn Shape`, and
`impl Shape` in a parameter means "any type that implements it".

Operators are traits too (`Add`, `Index`, ..), and a handful of traits such as `Debug` and `Eq` are implemented for your
types automatically when all their parts have them.

---

## Packages, imports and visibility

- **A folder is a package.** Every `.sol` file in a folder belongs to the same package and sees everything in it.
- **Items are private to their package** unless marked `pub` (or `pub(crate)`).
- **Imports are per file:**

```sol
import (
    std.fmt.Display
    crate.parser.{parse, Expr}
)
```

`crate.` starts at the root of your crate, `extern.name.` at a dependency. Both can also be written inline without an
import: `crate.shapes.area(s)`.

Dependencies are listed in `Sol.toml`. A Rust crate can be listed there too and imported like a sol crate.

---

## Errors and panics

Recoverable errors are values: `Res<T, E>` and `?`. A fault type is usually an enum that implements `Display`.

Bugs panic: `panic("message")`, an index out of range, integer overflow in debug builds, division by zero. A panic
unwinds and runs destructors; `std.panic.catch` can stop it at a boundary.

## Testing

Tests live next to the code in `test_*.sol` files of the same package:

```sol
#[test]
addsUp() { assertEq(add(2, 3), 5) }

#[test]
#[shouldPanic("division by zero")]
divides() { divide(1, 0) }
```

A fenced `sol` block in a doc comment is a doc test and runs with the others.

---

## Concurrency and async

`async` functions return futures that you `.await`. Concurrency is **structured**: every spawned job belongs to a `task`
block, and the block waits for all of them before it ends.

```sol
pub async fetchUser(id int) Res<str, NetFault> { client.get(f"/users/{id}").await? }

task {
    a := spawn { fetchUser(1).await }
    b := spawn { fetchUser(2).await }
    (a.await, b.await)
}
```

`spawn.parallel { .. }` runs CPU work on worker threads. Threads, channels, mutexes and atomics are in `std` as well.

---

## Compile time

A `const` function can run at compile time. `const if`, `const for` and `const match` choose code while compiling, and
types can be inspected through reflection (`T.type`). This covers most of what Rust needs macros for; sol has no
macros.

## Talking to C

```sol
#[link("c")]
extern "C" (
    #[extern(name("abs"))]
    cAbs(x CInt) CInt                       // safe to call: no `unsafe` written
    unsafe printf(fmt &CStr, ..) CInt        // variadic, always unsafe
)

pub main() {
    n := cAbs(-3)                           // the literal takes the type `CInt`
    unsafe { printf(c"%d\n", n) }
}
```

- C's `int`, `long`, `char` and friends are their own types (`CInt`, `CLong`, `CChar`, ..), so a binding that compiles
  on Linux also compiles on Windows, where `long` is smaller.
- `c"text"` is a NUL-terminated C string literal.
- Raw pointers are `Ptr<T>` and `PtrMut<T>`. Turning one into a reference names what keeps the memory alive:
  `p.asRefIn(&owner)`. There are no references with a made-up lifetime.

---

## Coming from Rust

| Rust | sol |
|---|---|
| `fn add(a: i32, b: i32) -> i32 { a + b }` | `add(a i32, b i32) i32 => a + b` |
| `let x = 1;` / `let mut x = 1;` | `x := 1` / `mut x := 1` |
| `x as u8` | `u8.(x)` (lossless), `u8.tryFrom(x)`, `u8.lossy(x)` |
| `x.clone()` | `x.copy` |
| `self`, `Self` | `this`, `This` |
| `loop`, `while c` | `for { }`, `for c { }` |
| `\|x\| x + 1` | `Fn{ x => x + 1 }` or `Fn{ it + 1 }` |
| `impl Trait for Point { .. }` | `Point::impl Trait { .. }` |
| `impl Point { .. }` | `Point::{ .. }` |
| `Option<T>`, `Some(x)`, `None` | `?T`, `Some(x)`, `None` |
| `opt.unwrap_or(0)` | `opt.None{ 0 }` |
| `let Ok(v) = r else { return };` | `v := r.Err{ return }` |
| `Vec<T>`, `&[T]` | `[dyn]T`, `[&]T` |
| `String` | `StringBuilder` (growing) or `str` (owned) |
| `fn f<'a>(x: &'a str)` | `f(x &'a str)` |
| `#[derive(Debug, Clone)]` | nothing: implicit traits, and `.copy` |

Writing the Rust form is a compile error that names the sol form, and `sol fix` can rewrite most of them for you.

## Coming from Go

A lot will look familiar: `:=`, `name type` order, no semicolons, `for` as the only loop, and a folder as a package. The
big difference is memory: Go has a garbage collector, sol has owners and borrows. If you want Go's model with sol's
syntax, that is **gol**.

| Go | sol |
|---|---|
| `func add(a, b int) int { return a + b }` | `add(a int, b int) int => a + b` (every parameter has its type) |
| `x := 1` | `x := 1`, and `mut x := 1` if it changes |
| `var x int` (zero value) | `x int := 0`: every declaration has a value |
| `Exported` / `unexported` by capital letter | `pub` / no `pub`; names are always camelCase |
| `type Meters float64` | `type Meters := distinct f64` |
| `type Alias = Other` | `type Alias := Other` |
| `const ( A = iota; B )` | `enum E as int ( A = 0, B = 1 )`, or a plain `enum E ( A, B )` |
| `type Point struct { X, Y float64 }` | `struct Point(x f64, y f64)` |
| `Point{X: 1, Y: 2}` | `Point(x: 1.0, y: 2.0)` (all fields, or `..` for the defaults) |
| `func (p *Point) Scale(by float64) { .. }` | `Point::{ scale(&mut this, by f64) { .. } }` |
| `type Shape interface { Area() float64 }` | `trait Shape { area(&this) f64 }` |
| a type satisfies an interface by having the methods | a type says so: `Circle::impl Shape { .. }` |
| `any`, `interface{}` | `dyn Any`, or a generic `<T>` |
| `func Max[T cmp.Ordered](a, b T) T` | `max<T: Ord>(a T, b T) T` |
| `nil` | `None` of a `?T`; references are never nil |
| `v, err := f(); if err != nil { return err }` | `v := f()?` |
| `if err != nil { return fmt.Errorf("read: %w", err) }` | `v := f()->Err{ f"read: {it}" }?` |
| `switch x { case 1: .. }` | `match x { 1 => .., _ => .. }` |
| `for i := 0; i < n; i++ { }` | `for i in 0..n { }` |
| `for i, v := range xs { }` | `for i, v in xs { }` |
| `for cond { }`, `for { }` | the same |
| `[]int` | `[dyn]int` (owned, growing) or `[&]int` (a borrowed view) |
| `[3]int` | `[3]int` |
| `make([]int, 0)`, `append(xs, 1)`, `len(xs)` | `[dyn]int.()`, `xs.push(1)`, `xs.len()` |
| `map[string]int{}` | `Map<str, int>.()` |
| `fmt.Sprintf("%d items", n)` | `f"{n} items"` |
| `defer f.Close()` | nothing: `Drop` closes it; for anything else `guard := onExit(Fn{=> .. })` |
| `go work()` | `spawn { work() }` inside a `task { }` block, which waits for it |
| `ch := make(chan int)` | `(tx, rx) := channel<int>()` |
| `select` | `race(a, b).await`, `timeout(limit, f).await` |
| `panic` / `recover` | `panic` / `std.panic.catch` |
| `x_test.go`, `func TestX(t *testing.T)` | `test_x.sol`, `#[test] x() { assertEq(..) }` |
| struct embedding | none: a field plus methods, or a trait with default methods |

---

## Being strict (optional)

Plain sol is the language above. A crate or a file can opt in to stricter checking for code that must not fail:

```sol
#![strict(critical)]
```

The levels `careful` and `critical` add rules such as "no unbounded loops" and "prove that this addition cannot
overflow". For the second, sol has explicit overflow operators: `+%` wraps, `+|` saturates and `+?` gives `None` on
overflow. Contracts and property tests are designed for the same purpose. These parts are still proposals
(GRAMMAR sections 10 to 12).

## Status

The language is designed; the compiler is being built in slices. It parses, resolves, type-checks and runs
programs in a MIR interpreter today; an LLVM backend comes later. See `TODO.md` for where it stands.
