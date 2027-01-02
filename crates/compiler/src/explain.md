# Faults

What `sol explain <name>` prints. The tests of `fault_explain.rs` compile every example.

## Io
A source file or folder of the crate could not be read.

## MissingCrateRoot
The `src` folder of a crate has neither a `main` nor a `lib` file (`.sol` or `.gol`).

## MixedPackage
A package holds both `.sol` and `.gol` files: move one kind into a package of its own.

## BadMainSignature
The `main` of a program takes nothing or the `System`, and returns nothing or a `Res<none, E>` whose `E` shows.
```err
// file: main.sol
pub main(n int) {}
```
```ok
// file: main.sol
pub main(sys System) {}
```

## MissingMain
A program needs a `pub main` in `src/main.sol`.
```err
// file: main.sol
helper() {}
```
```ok
// file: main.sol
pub main() {}
```

## MainInLibrary
A library has no `pub main`: a program has its `main` in `src/main.sol`.
```err
pub main() {}
```
```ok
pub start() {}
```

## Utf8
Bytes of the source could not be read as text.

## InvalidUtf8
A source file is not valid UTF-8.

## ParseNumber
A number, string, char or comment is not written correctly: a digit is missing, an escape is unknown or the end is not there.
```err
f() {
    x := 0x
}
```
```ok
f() {
    x := 0x1f
}
```

## InvalidToken
A character that starts no token of sol.
```err
f() {
    x := `
}
```
```ok
f() {
    x := 1
}
```

## BareCarriageReturn
A carriage return without a line feed. Lines end with `\n` or `\r\n`.

## NulInSource
A NUL character in the source.

## BidiControl
A bidirectional control character, which can make code read differently from how it parses.

## NonAsciiIdentifier
Names are ASCII only.
```err
f() { é := 1 }
```
```ok
f() { e := 1 }
```

## UnknownAbi
Only `"C"` is an ABI an `extern` block can have.
```err
extern "Rust" ( unsafe f() )
```
```ok
extern "C" ( unsafe f() )
```

## LimitWithoutElse
A loop with `limit` needs an `else` that says what happens when it wanted more rounds.
```err
f() { for i in 0..10 limit 5 { } }
```
```ok
f() { for i in 0..10 limit 5 { } else { } }
```

## ElseWithoutLimit
`else` of a loop needs a `limit`: it is not the `for .. else` of Python.
```err
f() { for i in 0..10 { } else { } }
```
```ok
f() { for i in 0..10 limit 5 { } else { } }
```

## BodyInExternBlock
A function of an `extern` block is declared only: it has no body.
```err
extern "C" ( unsafe f() { } )
```
```ok
extern "C" ( unsafe f() )
```

## MisplacedExternAttribute
`#[extern(..)]` belongs to a function of an `extern` block.
```err
#[extern(name("abs"))]
f() {}
```
```ok
extern "C" (
    #[extern(name("abs"))]
    unsafe absolute(x i32) i32
)
```

## ExpectedIdent
A name was expected here.
```err
struct (x int)
```
```ok
struct P(x int)
```

## ExpectedExactToken
One certain token was expected here.
```err
f() {
    x := )
}
```
```ok
f() {
    x := 1
}
```

## ExpectedOneOfTokens
One of a few tokens was expected here, such as the `,` between two items of a list.
```err
g(a int, b int) {}
f() { g(1 2) }
```
```ok
g(a int, b int) {}
f() { g(1, 2) }
```

## InvalidInImport
Something that cannot stand in an `import`.
```err
import 1
```
```ok
import std.fmt
```

## InvalidImportPath
An `import` whose path is not one.
```err
import
f() {}
```
```ok
import std.fmt
f() {}
```

## EmptyImportGroup
An import group cannot be empty.
```err
import std.{}
```
```ok
import std.{fmt}
```

## ModifierInvalidInStatement
A modifier on a statement that cannot have it.
```err
mut struct P(x int)
```
```ok
struct P(x int)
```

## MutOnConstructorPattern
`mut` goes on a field of a pattern, not on the whole pattern.
```err
struct P(x int)
f() { mut P(x:) := P(x: 1) }
```
```ok
struct P(x int)
f(p P) {
    P(x: mut y) := p
    y = 2
}
```

## MutOnFunction
A function has no `mut` modifier: its modifiers are `const` and `unsafe`.
```err
mut f() {}
```
```ok
const f() {}
```

## ExpectedPatternStart
A pattern was expected: a name, `_`, `(` or `{`.
```err
f() {
    (a, +) := (1, 2)
}
```
```ok
f() {
    (a, b) := (1, 2)
}
```

## InvalidSymbolHere
A symbol that cannot stand at this place.

## ExpectedType
A type was expected.
```err
f(a 1) {}
```
```ok
f(a int) {}
```

## NestedTooDeeply
Brackets or blocks are nested deeper than the parser follows.
```err
f() { x := ((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((1)))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))) }
```
```ok
f() { x := ((1)) }
```

## Unsupported
Syntax that is part of sol and not built yet.

## NewlineBeforeCloser
A line break before the closer of a list needs a `,` after the last item.
```err
g(a int) {}
f() { g(1
) }
```
```ok
g(a int) {}
f() { g(1,
) }
```

## ExpectedStatementEnd
A statement ends at a line break or a `;`.
```err
f() { a := 1 b := 2 }
```
```ok
f() { a := 1; b := 2 }
```

## MisplacedSemicolon
A `;` is only for two statements on one line, or to drop the value at the end of a block.
```err
f() {
    a := 1;
    b := 2
}
```
```ok
f() {
    a := 1
    b := 2
}
```

## GolOnly
Syntax of gol in a `.sol` file.

## ReservedKeyword
A reserved word used as a name.
```err
f(await int) {}
```
```ok
f(waiting int) {}
```

## ReservedTypeName
A primitive type cannot be used as a name.
```err
struct int(x u8)
```
```ok
struct Int(x u8)
```

## MisplacedDoc
A doc comment stands before an item, field, variant, method or parameter.
```err
f() {
    x := ///said of nothing
        1
}
```
```ok
/// said of `f`
f() {
    x := 1
}
```

## MisplacedAttribute
An attribute cannot stand before an expression.
```err
f() { x := #[inline] 1 }
```
```ok
#[inline]
f() { x := 1 }
```

## MisplacedInnerAttribute
An inner attribute `#![..]` comes before everything else in its file.
```err
f() {}
//! said too late
```
```ok
//! said of the file
f() {}
```

## ViewMarkerOnName
Only a written type has the `&` of a view type, a name has none.
```err
struct V&(x &int)
V&::get(&this) int => *this.x
```
```ok
struct V&(x &int)
V::get(&this) int => *this.x
```

## StaticLifetimeDeclared
`'static` needs no declaration and cannot be declared.
```err
struct V&['static](x &'static int)
```
```ok
struct V&(x &'static int)
```

## EmptyStackedImpl
`impl(..)` needs at least one trait.
```err
struct P(x int)
P::impl() {}
```
```ok
struct P(x int)
P::impl(AutoClone) {}
```

## StackedImplBody
`impl(A, B)` has an empty body: write one `impl` for each trait that needs methods.
```err
struct P(x int)
P::impl(AutoClone) { x() {} }
```
```ok
struct P(x int)
P::impl(AutoClone) {}
```

## MixedPayloadFields
A variant names all of its payload fields or none.
```err
enum S (Rect(w int, int))
```
```ok
enum S (Rect(w int, h int))
```

## ExpectedLifetime
A lifetime such as `'a` was expected.
```err
struct V&[a](x &'a int)
```
```ok
struct V&['a](x &'a int)
```

## LifetimeInGenerics
Lifetimes are not written in `<..>`: a type names them after `&`, a function declares none.
```err
f<T, 'a>(a &'a int, t T) &'a int => a
```
```ok
f<T>(a &int, t T) &int => a
```

## LabelInInvalidContext
A label goes before a `for` loop or a block.
```err
f() { 'a: if true { } }
```
```ok
f() { 'a: for { break 'a } }
```

## EmptyStatement
A `;` needs a statement in front of it.
```err
f() { ; }
```
```ok
f() { }
```

## TopLevelKeywordInBody
This is only allowed at the top level of a file.
```err
f() { trait T {} }
```
```ok
trait T {}
f() {}
```

## RuntimeTypeInfo
What `X.type` gives, and the fields and variants it lists, exist only when compiling.
```err
struct Point(x int)
f() {
    info := Point.type
}
```
```ok
struct Point(x int)
f() {
    name := Point.type.name()
}
```

## NotATypeValue
Only a compile-time value that is a type, such as `field.ty`, stands where a type is written.
```err
g<T>() {}
f() {
    x := 1
    g<x.ty>()
}
```
```ok
struct Point(x int)
g<T>() {}
f() {
    const for field in Point.type.fields() {
        g<field.ty>()
    }
}
```

## ImplicitOutsideStd

`#[implicit]` is for `std`: a trait of another crate is asked for on each type.

```err
#[implicit] trait Loggable {}
```

```ok
trait Loggable {}
struct Point(x int)
Point::impl Loggable {}
```

## UnknownImplicitArgument

`#[implicit(..)]` takes `struct`, `enum` and `distinct`, and the crate switch `#![implicit(..)]` only `none`.

```err
#![implicit(crate)]
struct A()
```

```ok
#![implicit(none)]
struct A()
```

## UnknownTrait

`#[no(..)]` and `#[skip(..)]` name traits.

```err
#[no(NoSuchTrait)] struct A()
```

```ok
#[no(Clone)] struct A()
```

## UnusedDebugAttribute

`#[debug(..)]` replaces text of the generated `Debug`, and there is none here: the type excludes it, has its
own, or the same field is skipped.

```err
#[no(Debug)] struct Pin(#[debug("***")] code int)
```

```ok
#[no(Debug)] struct Pin(code int)
```

## RustSpelling
Something is written as in Rust: the fault gives the sol spelling.
```err
f() {
    int::make()
}
```
```ok
struct P()
P::make() P => P()
f() {
    p := P.make()
}
```

## ExpectedItem
The top level of a file holds items only.
```err
1 + 1
```
```ok
f() { x := 1 + 1 }
```

## MisplacedMemberType
A member type stands only in the block attached to the declaration of its owner.
```err
struct P(x int)
P::{ struct Q(y int) }
```
```ok
struct P(x int)::{ struct Q(y int) }
```

## GenericMemberType
A member type has the type parameters of its owner and none of its own.
```err
struct B<T>(x T)::{ struct S<U>(a U) }
```
```ok
struct B<T>(x T)::{ struct S(a T) }
```

## VisibilityNotAllowed
No `pub` here: a local is seen only in its block.
```err
f() { pub x := 1 }
```
```ok
f() { x := 1 }
```

## GlobalMutable
A global cannot be `mut`.
```err
mut N := 1
```
```ok
const N := 1
```

## GlobalNotConst
A global is written with `const`.
```err
N := 1
```
```ok
const N := 1
```

## ContinueWithValue
`continue` carries no value.
```err
f() { for { continue 1 } }
```
```ok
f() { x := for { break 1 } }
```

## DeclareTargetNotPattern
Left of `:=` stands a name or a pattern.
```err
f() { a.b := 1 }
```
```ok
f() { b := 1 }
```

## InvalidAssignTarget
Only a variable, field, index or dereference can be assigned to.
```err
f() { 1 = 2 }
```
```ok
f() { mut x := 1
    x = 2 }
```

## NamedPayloadAttribute
A named payload field takes no attribute.
```err
enum E (A(#[from] x int))
```
```ok
struct F()
enum E (A(#[from] F))
```

## MissingForPattern
A generator head needs a pattern, `_` when the value is not used.
```err
f() {
    a := [for 3 => 0]
}
```
```ok
f() {
    a := [dyn]int.[for _ in 3 => 0]
}
```

## TwoSliceRests
A slice pattern has at most one `..`.
```err
f(s &[&]int) int => match s {
    [.., a, ..] => 1,
    _ => 0,
}
```
```ok
f(s &[&]int) int => match s {
    [.., a] => 1,
    _ => 0,
}
```

## DanglingClosureComma
The parameters of a closure do not end with a comma.
```err
const G := Fn{a, => 1}
```
```ok
const G := Fn{a int => a}
```

## EmptyClosure
A closure needs a body.
```err
const G := Fn{}
```
```ok
const G := Fn{=> 1}
```

## EmptyTuplePattern
A tuple pattern needs an element.
```err
f() { () := 1 }
```
```ok
f() { (a, b) := (1, 2) }
```

## EmptyConstructorPattern
A pattern after a name needs a field or `..`.
```err
struct P(x int)
f(p P) { P() := p }
```
```ok
struct P(x int)
f(p P) { P(..) := p }
```

## EmptyTypeArguments
Type arguments cannot be empty.
```err
g<T>(a T) {}
f() { g<>(1) }
```
```ok
g<T>(a T) {}
f() { g<int>(1) }
```

## UnitIsNotAType
`()` is not a type: write `none`.
```err
f() () {}
```
```ok
f() none {}
```

## MixedTupleTypeNames
The parts of a tuple type are all named or none of them.
```err
f(a (x int, int)) {}
```
```ok
f(a (x int, y int)) {}
```

## ExpectedArrayLength
After `[` of an array type stands a length, `_`, `&`, `dyn` or `]`.
```err
f(a [+]int) {}
```
```ok
f(a [3]int) {}
```

## ThisNotFirstParameter
`this` is the first parameter of a method.
```err
struct P(x int)
P::get(a int, &this) int => a
```
```ok
struct P(x int)
P::get(&this, a int) int => a
```

## EmptyGenericParameters
Generic parameters cannot be empty.
```err
f<>() {}
```
```ok
f<T>(a T) {}
```

## UnknownGenericParameter
A name that is not one of the generic parameters.
```err
f<T>(a T) where U: Display {}
```
```ok
f<T>(a T) where T: Display {}
```

## RequiredAfterOptionalParameter
A required parameter cannot follow one with a default.
```err
f(a int = 1, b int) {}
```
```ok
f(b int, a int = 1) {}
```

## ExpectedFunctionBody
A function needs a body: `{` or `=>`.
```err
f() int
```
```ok
f() int => 1
```

## InclusiveRangeWithoutEnd
A range with `..=` needs an end.
```err
f() { r := 0..= }
```
```ok
f() { r := 0..=9 }
```

## ChainedRange
Ranges cannot be chained.
```err
f() { r := 0..1..2 }
```
```ok
f() { r := 0..2 }
```

## ChainedOperator
A comparison cannot be chained.
```err
f(a int) bool => 0 < a < 9
```
```ok
f(a int) bool => 0 < a && a < 9
```

## ExpectedMemberName
A member name was expected after `.`.
```err
struct P(x int)
f(p P) {
    x := p->else{ }
}
```
```ok
struct P(x int)
f(p P) {
    x := p.x
}
```

## EmptyIndex
An index cannot be empty.
```err
f(a [3]int) { b := a[] }
```
```ok
f(a [3]int) { b := a[0] }
```

## LiteralOutOfRange
A number that does not fit its type.
```err
f() { x := u8.(1)
    y := x + 300 }
```
```ok
f() { x := u8.(1)
    y := x + 200 }
```

## UnsupportedFormat
What follows the `:` in a hole of an f-string is not a format spec.
```err
f(x int) str => f"{x:zz}"
```
```ok
f(x int) str => f"{x:>5}"
```

## LimitNeedsInteger
Only an integer type or `char` takes a `limit`.
```err
type Half := f64 limit 0.0..=0.5
```
```ok
type Percent := u8 limit 0..=100
```

## EmptyLimit
The range of a `limit` holds no value.
```err
type Bad := u8 limit 9..=1
```
```ok
type Digit := u8 limit 0..=9
```

## LimitOperator
A limited type has no arithmetic. Compute on its base and come back with `tryFrom`.
```err
type Percent := u8 limit 0..=100
f(q Percent) u8 => q + 1
```
```ok
type Percent := u8 limit 0..=100
f(q Percent) u8 => u8.(q) + 1
```

## PositionalAfterNamed
An argument without a name cannot follow a named one.
```err
g(a int, b int) {}
f() { g(a: 1, 2) }
```
```ok
g(a int, b int) {}
f() { g(1, b: 2) }
```

## RedundantVisibility
A warning: a field's `mut` already gives this visibility. `mut(crate)` makes the field readable in the crate, and
`mut` without `pub` lets nobody assign it who could not already.
```err
struct P(pub(crate) mut(crate) x int)
```
```ok
struct P(mut(crate) x int)
```

## CastParameterCount
A cast takes one parameter, or none for the default value.
```err
struct P(x int)
P::This.(a int, b int) => P(x: a)
```
```ok
struct P(x int)
P::This.(a int) => P(x: a)
```

## CastValueCount
A cast takes one value, or none for the default value.
```err
f() { x := u8.(1, 2) }
```
```ok
f() { x := u8.(1) }
```

## RestNotLast
`..` is the last entry of a struct literal.
```err
struct P(x int)
f(p P) {
    P(.., x:) := p
}
```
```ok
struct P(x int)
f(p P) {
    P(x:, ..) := p
}
```

## UpdateNotLast
A struct update `..` or `..base` is the last argument, and there is one only.
```err
struct P(x int = 0, y int = 0)
f() { p := P(.., x: 1) }
```
```ok
struct P(x int = 0, y int = 0)
f() { p := P(x: 1, ..) }
```

## ChainedTupleIndex
`t.0.1` reads as a number: write `(t.0).1`.
```err
f() { t := ((1, 2), 3)
    x := t.0.1 }
```
```ok
f() { t := ((1, 2), 3)
    x := (t.0).1 }
```

## ExpectedMatchArmEnd
Match arms are separated by a `,` or a line break.
```err
f() { x := match 1 { 0 => 1 _ => 2 } }
```
```ok
f() { x := match 1 { 0 => 1, _ => 2 } }
```

## EmptyMatchArm
A match arm needs a value or a block.
```err
f() {
    x := match 1 {
        , _ => 2
    }
}
```
```ok
f() {
    x := match 1 {
        0 => 1,
        _ => 2,
    }
}
```

## DuplicateItem
Two items, or two members of a type, with one name.
```err
f() {}
f() {}
```
```ok
f() {}
g() {}
```

## PackageItemClash
A name is a package or an item of a package, never both.
```err
net() {}
// file: net/a.sol
pub g() {}
```
```ok
network() {}
// file: net/a.sol
pub g() {}
```

## AddCrate
A crate could not be added to the compilation, for example one added twice.

## UnknownCrate
The crate is not a dependency of this one.
```err
f() { extern.nothere.g() }
```
```ok
g() {}
f() { crate.g() }
```

## UnknownPackage
There is no package of this name.
```err
import crate.nothere.{g}
```
```ok
import std.fmt.{Display}
```

## UnknownItem
The package, or the type, has no item or member of this name.
```err
struct P(x int)
f(p P) int => p.y
```
```ok
struct P(x int)
f(p P) int => p.x
```

## PrivateItem
The item is private and cannot be used from here.
```err
f() { crate.net.g() }
// file: net/a.sol
g() {}
```
```ok
f() { crate.net.g() }
// file: net/a.sol
pub(crate) g() {}
```

## PathNotValue
A crate or a package is no value: name an item of it.
```err
f() {
    x := extern.std
}
```
```ok
const N := 1
f() {
    x := crate.N
}
```

## UnknownName
Nothing of this name is here: no local, item, import or prelude name.
```err
f() { x := nope }
```
```ok
f() { nope := 1
    x := nope }
```

## AmbiguousName
Two glob imports bring the name in: import the one you mean by name.
```err
import crate.a.*
import crate.b.*
f() { g() }
// file: a/a.sol
pub g() {}
// file: b/b.sol
pub g() {}
```
```ok
import crate.a.*
f() { g() }
// file: a/a.sol
pub g() {}
// file: b/b.sol
pub g() {}
```

## OrphanMethod
A method for a type of another crate that others could see: make it `pub(crate)` or private.
```err
pub str::shout(&this) int => 1
```
```ok
str::shout(&this) int => 1
```

## UnresolvedType
There is no type of this name to add the method to: import it.
```err
Nope::get() {}
```
```ok
struct P(x int)
P::get() {}
```

## ShadowsStandardMethod
A method with the name of one the standard library has for this type: yours is used here.
```err
str::len(&this) uint => 0
```
```ok
str::length(&this) uint => 0
```

## ImportCycle
An import that leads back to itself without reaching a declaration.
```err
import crate.a.{g}
// file: a/a.sol
pub import crate.b.{g}
// file: b/b.sol
pub import crate.a.{g}
```
```ok
import crate.a.{g}
// file: a/a.sol
pub import crate.b.{g}
// file: b/b.sol
pub g() {}
```

## ShadowedName
A name that is already one in this scope: sol has no shadowing.
```err
f() { x := 1
    x := 2 }
```
```ok
f() { x := 1
    y := 2 }
```

## LocalFromOuterFunction
A nested function cannot read a variable of the function around it: use a closure.
```err
f() {
    x := 1
    g() int => x
}
```
```ok
f() {
    x := 1
    g(x int) int => x
}
```

## NonLocalImpl
A method or impl in a body is only for a type declared in the same block.
```err
f() {
    int::impl Display {}
}
```
```ok
f() {
    struct P()
    P::{
        g(&this) {}
    }
}
```

## BreakOutsideLoop
`break` and `continue` need a loop around them.
```err
f() { break }
```
```ok
f() { for { break } }
```

## BreakValueWithHead
Only `for { }`, without a head, gives a value.
```err
f() { x := for i in 0..3 { break i } }
```
```ok
f() { x := for { break 1 } }
```

## ZeroLimit
The body of a loop with `limit 0` never runs.
```err
f() { for i in 0..3 limit 0 { } else { } }
```
```ok
f() { for i in 0..3 limit 3 { } else { } }
```

## ContinueInLimitElse
`continue` in the `else` of a limited loop continues the loop around it.
```err
f() { for { for i in 0..3 limit 1 { } else { continue }
    break } }
```
```ok
f() { for { for i in 0..3 limit 1 { } else { break }
    break } }
```

## UnknownLabel
No loop or block with this label is around here.
```err
f() { for { break 'missing } }
```
```ok
f() { 'a: for { break 'a } }
```

## NotYetLowered
Code that parses and is not handled by the compiler yet.

## NotYetSupported
Part of the language that the compiler does not handle yet.

## MismatchedTypes
A value of another type than is wanted here.
```err
f() int => true
```
```ok
f() int => 1
```

## UnexpectedArgument
More arguments than there are parameters.
```err
g(a int) {}
f() { g(1, 2) }
```
```ok
g(a int) {}
f() { g(1) }
```

## UnknownArgument
A named argument that is no parameter.
```err
g(a int) {}
f() { g(b: 1) }
```
```ok
g(a int) {}
f() { g(a: 1) }
```

## DuplicateArgument
A parameter or field given twice.
```err
g(a int) {}
f() { g(1, a: 2) }
```
```ok
g(a int) {}
f() { g(a: 2) }
```

## AssignToImmutable
A change of something that is not `mut`.
```err
f() { x := 1
    x = 2 }
```
```ok
f() { mut x := 1
    x = 2 }
```

## CannotInfer
Nothing decides this type: write it.
```err
f() { x := .None }
```
```ok
f() { x ?int := .None }
```

## TypeArgumentCount
Too many or too few type arguments.
```err
g<T>() {}
f() { g<int, int>() }
```
```ok
g<T>() {}
f() { g<int>() }
```

## BoundNotMet
A type does not implement a trait that is asked of it.
```err
struct P(x int)
g<T: Display>(a T) {}
f() { g(P(x: 1)) }
```
```ok
struct P(x int)
g<T: Display>(a T) {}
f() { g(1) }
```

## MissingTraitItem
An impl without an associated type the trait asks for.
```err
struct P(x int)
trait T { type Out }
P::impl T {}
```
```ok
struct P(x int)
trait T { type Out }
P::impl T { type Out := int }
```

## UnknownTraitItem
An impl with something its trait does not have.
```err
struct P(x int)
trait T {}
P::impl T { g(&this) {} }
```
```ok
struct P(x int)
trait T { g(&this) }
P::impl T { g(&this) {} }
```

## TraitItemMismatch
An item of an impl that is declared unlike in its trait.
```err
struct P(x int)
trait T { g(&this) }
P::impl T { g(&this, a int) {} }
```
```ok
struct P(x int)
trait T { g(&this) }
P::impl T { g(&this) {} }
```

## CannotDerive
A type cannot get an implicit trait because one of its parts does not have it.
```err
struct W(s str)
W::impl AutoClone {}
```
```ok
struct W(n int)
W::impl AutoClone {}
```

## MissingPatternField
A pattern that leaves fields out without `..`.
```err
enum S (R(w int, h int))
f(s S) int => match s { .R(w: _) => 1 }
```
```ok
enum S (R(w int, h int))
f(s S) int => match s { .R(w: _, ..) => 1 }
```

## UnsafeCall
An `unsafe` function is called in an `unsafe` block.
```err
unsafe g() {}
f() { g() }
```
```ok
unsafe g() {}
f() { unsafe { g() } }
```

## TypeCycle
A type that is defined through itself.
```err
type A := B
type B := A
```
```ok
type A := B
type B := int
```

## MissingTraitMethod
An impl without a method its trait asks for.
```err
struct P(x int)
trait T { g(&this) }
P::impl T {}
```
```ok
struct P(x int)
trait T { g(&this) }
P::impl T { g(&this) {} }
```

## NotObjectSafe
A trait with an associated constant has no trait objects.
```err
trait T { const N int }
f(a &dyn T) {}
```
```ok
trait T { g(&this) }
f(a &dyn T) {}
```

## OverlappingImpl
Two impls of one trait for the same type.
```err
struct P(x int)
trait T {}
P::impl T {}
P::impl T {}
```
```ok
struct P(x int)
trait T {}
P::impl T {}
```

## NotCallableOnDyn
A method that cannot be called through a trait object.
```err
trait T { same(&this, o &This) bool }
f(a &dyn T, b &dyn T) { x := a.same(b) }
```
```ok
trait T { g(&this) }
f(a &dyn T) { a.g() }
```

## UnsizedByValue
`This` may be unsized in a trait: a method that takes or gives it by value says `where This: Sized`.
```err
trait T { g(this) }
```
```ok
trait T { g(this) where This: Sized }
```

## UnspecifiedAssocType
A `dyn` type has to say what each associated type is.
```err
trait T { type Out
    g(&this) }
f(a &dyn T) {}
```
```ok
trait T { type Out
    g(&this) }
f(a &dyn T<Out = int>) {}
```

## UnsizedValue
A value of an unsized type lives only behind a pointer.
```err
trait Shape {}
f(shape dyn Shape) {}
```
```ok
trait Shape {}
f(shape &dyn Shape) {}
```

## UntypedGenerator
A generator takes its type from where it goes, or from the type written before it.
```err
f() { list := [for i in 3 => i] }
```
```ok
f() { list := [dyn]int.[for i in 3 => i] }
```

## ForeignInherent
A method block with generics in front would add methods to every slice of the program, so only `std` writes one.
```err
<T> [..]T::{ twice(&this) uint => this.len() * 2 }
```
```ok
trait Twice { twice(&this) uint }
<T> [..]T::impl Twice {
    twice(&this) uint => this.len() * 2
}
```

## BlanketInherent
A bare parameter heads only an `impl`.
```err
<T> T::{ me(&this) bool => true }
```
```ok
trait Me { me(&this) bool }
<T> T::impl Me {
    me(&this) bool => true
}
```

## UntypedEmptyArray
An empty array takes the type of its items from where it goes.
```err
f() { xs := [] }
```
```ok
f() { xs [0]int := [] }
```

## AssocTypeDefault
An associated type has no default.
```err
trait T { type Out := int }
```
```ok
trait T { type Out }
```

## BindingInNegatedPattern
A name cannot be bound by `is not`.
```err
f(a ?int) { if a is not .Some(n) { } }
```
```ok
f(a ?int) { if a is not .Some(_) { } }
```

## PositionalNamedField
The variant names its fields, so a pattern names them too.
```err
enum S (R(w int))
f(s S) int => match s { .R(w) => w }
```
```ok
enum S (R(w int))
f(s S) int => match s { .R(w:) => w }
```

## UnknownChainVariant
The blocks of a chain `.A{..}.B{..}` are all variants of the value the chain starts on. To go on with what the chain
gives, end it first: with parentheses or a second statement.
```err
f(o ??int) ?int => o.None{ return None }.Err{ return None }
```
```ok
f(o ??int) int => (o.None{ return 0 }).None{ return 1 }
```

## DuplicateChainVariant
A chain names each variant once.
```err
f(o ?int) int => o.None{0}.None{1}
```
```ok
f(o ?int) int => o.None{0}
```

## WrongShorthandArity
A variant block that is only the name of a function applies it to the payload, so the function takes one value,
and none for a variant without payload.
```err
two(a int, b int) int => a + b
f(o ?int) int => o.Some{two}.else{ 0 }
```
```ok
double(a int) int => a * 2
f(o ?int) int => o.Some{double}.else{ 0 }
```

## NotTryType
`?` works on an enum with a `#[pass]` variant.
```err
enum E (A, B)
g(e E) ?int {
    e?
    None
}
```
```ok
g(a ?int) ?int {
    x := a?
    Some(x)
}
```

## MissingEnumValue
An enum `as` text, `char` or `bool` gives every variant a value.
```err
enum Op as &str (Add = "+", Sub)
```
```ok
enum Op as &str (Add = "+", Sub = "-")
```

## DuplicateEnumValue
Two variants of an enum have different values.
```err
enum Op as &str (Add = "+", Plus = "+")
```
```ok
enum Op as &str (Add = "+", Plus = "p")
```

## TryFromPayloadEnum
`E.tryFrom(x)` makes a variant from its value alone, so no variant may have a payload.
```err
enum Event as &str (Click(int) = "click", Key = "key")
f() { found := Event.tryFrom("key") }
```
```ok
enum Event as &str (Click = "click", Key = "key")
f() { found := Event.tryFrom("key") }
```

## LangItemOutsideStd
Only `std` marks an item for the compiler with `#[lang(..)]`.
```err
#[lang(Option)]
enum Maybe (Yes, No)
```
```ok
enum Maybe (Yes, No)
```

## CapabilityAttribute
Only `std` marks a type a capability: otherwise any code could make itself the right to reach the world.
```err
#[capability(fs)]
struct Files(id uint)
```
```ok
struct Files(id uint)
```

## NoTestBackend
A test that takes a `Process`, or uses the one of its `System`, has none to use: write `#[real(process)]` to get the real one.
```err
#[test]
starts(sys System) {
    process := &sys.process
}
```
```ok
#[test]
#[real(process)]
starts(sys System) {
    process := &sys.process
}
```

## OperatorOutsideStd
Only `std` binds an operator.
```err
trait T {
    #[operator("+")]
    g(&this)
}
```
```ok
trait T {
    g(&this)
}
```

## OperatorNotOnTraitMethod
An operator is bound to a method of a trait.

## UnknownOperator
This is no operator.

## DuplicateOperator
The operator has a method already.

## QuestionMismatch
The function does not return an enum with the exit of this `?`.
```err
f(a ?int) int => a?
```
```ok
f(a ?int) ?int => Some(a?)
```

## DropAutoClone
A `Drop` type cannot be `AutoClone` too.
```err
struct P(x int)
P::impl AutoClone {}
P::impl Drop { drop(&mut this) {} }
```
```ok
struct P(x int)
P::impl Drop { drop(&mut this) {} }
```

## ExplicitDrop
`drop` runs on its own when a value goes away: `drop(value)` ends one early.
```err
struct P(x int)
P::impl Drop { drop(&mut this) {} }
f() { mut p := P(x: 1)
    p.drop() }
```
```ok
struct P(x int)
P::impl Drop { drop(&mut this) {} }
f() { p := P(x: 1)
    drop(p) }
```

## NoValueVariant
A type used with `?` has one variant without `#[pass]`.
```err
enum E (#[pass] A, #[pass] B)
f(e E) E { x := e?
    e }
```
```ok
enum E (V(int), #[pass] B)
f(e E) E { x := e?
    E.V(x) }
```

## ManyValueVariants
A type used with `?` has one variant without `#[pass]`, not more.
```err
enum E (A, B, #[pass] C)
f(e E) E { x := e?
    e }
```
```ok
enum E (A(int), #[pass] C)
f(e E) E { x := e?
    E.A(x) }
```

## AmbiguousMethod
More than one trait in scope has this method for the type.
```err
struct P(x int)
trait A { g(&this) }
trait B { g(&this) }
P::impl A { g(&this) {} }
P::impl B { g(&this) {} }
f(p P) { p.g() }
```
```ok
struct P(x int)
trait A { g(&this) }
P::impl A { g(&this) {} }
f(p P) { p.g() }
```

## FieldNotMethod
A call of a field. `x.f()` always calls a method; a closure in a field is called as `(x.f)()`.
```err
struct P(x int)
f(p P) int => p.x()
```
```ok
struct P(x int)
P::x(&this) int => this.x
f(p P) int => p.x() + p.x
```

## MismatchedOperands
The two sides of an operator have different types.
```err
f(a i32, b i64) { x := a + b }
```
```ok
f(a i32, b i64) { x := i64.(a) + b }
```

## NotFfiSafe
The type has no C layout, so it cannot be in the signature of a foreign function.
```err
extern "C" ( unsafe g(a str) )
```
```ok
extern "C" ( unsafe g(a i32) )
```

## LossyCast
The value does not fit the type on every target: use `tryFrom` or `lossy`.
```err
f(a i64) { x := u8.(a) }
```
```ok
f(a u8) {
    x := i64.(a)
}
```

## NotCType
A sol type where C has one of another size: use the type of `std.ffi`.
```err
extern "C" ( unsafe abs(x int) int )
```
```ok
import std.ffi.{CInt}
extern "C" ( unsafe abs(x CInt) CInt )
```

## FloatToInt
A float is never an integer.
```err
f() { x int := 1.5 }
```
```ok
f() { x f64 := 1.5 }
```

## MissingLangItem
The standard library lacks an item the compiler needs: not a fault of your code.

## MissingArgument
No value for a parameter or field that has no default.
```err
g(a int) {}
f() { g() }
```
```ok
g(a int) {}
f() { g(1) }
```

## StructPositionalArg
A struct takes named arguments only.
```err
struct P(x int)
f() { p := P(1) }
```
```ok
struct P(x int)
f() { p := P(x: 1) }
```

## AssignToPrivateField
The field cannot be assigned from this package.
```err
import crate.a.{P}
f(p &mut P) { p.x = 2 }
// file: a/a.sol
pub struct P(pub x int)
```
```ok
import crate.a.{P}
f(p &mut P) { p.x = 2 }
// file: a/a.sol
pub struct P(pub mut(crate) x int)
```

## AssignToConst
A constant has one value: it cannot be assigned.
```err
const COUNT := 3
f() { COUNT = 4 }
```
```ok
const COUNT := 3
f() { mut count := COUNT; count = 4 }
```

## ConstCycle
Two constants cannot need each other, and neither can one need itself.
```err
const A u8 := B
const B u8 := A
```
```ok
const A u8 := 1
const B u8 := A
```

## ConstFuelExhausted
Working out a constant takes too many steps. The budget is 10 000 000, `#![constFuel(n)]` at the top of the file changes it.
```err
#![constFuel(100)]
const sum() int {
    mut all := 0
    for all < 1000 { all += 1 }
    all
}
const A := sum()
```
```ok
const sum() int {
    mut all := 0
    for all < 1000 { all += 1 }
    all
}
const A := sum()
```

## ConstDepth
The calls in a constant are nested deeper than 256.
```err
const down(n int) int => if n == 0 { 0 } else { down(n - 1) }
const A := down(300)
```
```ok
const down(n int) int => if n == 0 { 0 } else { down(n - 1) }
const A := down(100)
```

## ConstPanic
A constant panics while it is worked out: `panic`, `constPanic`, `todo` or `unreachable` is reached.
```err
const checked(n int) int {
    if n > 100 { constPanic("too large") }
    n
}
const A := checked(200)
```
```ok
const checked(n int) int {
    if n > 100 { constPanic("too large") }
    n
}
const A := checked(20)
```

## ConstOverflow
A number in a constant does not fit its type.
```err
const A u8 := 200 + 100
```
```ok
const A u16 := 200 + 100
```

## ConstDivideByZero
A constant divides by zero.
```err
const A := 1 / 0
```
```ok
const A := 1 / 1
```

## UpdateFromReference
A struct cannot be updated from a reference.
```err
struct P(x int)
f(a &P) P => P(..a)
```
```ok
struct P(x int)
f(a P) P => P(..a)
```

## PrivateFieldUpdate
The update would set a field this package cannot assign.
```err
import crate.a.{P}
f(a P) P => P(..a)
// file: a/a.sol
pub struct P(pub x int)
```
```ok
import crate.a.{P}
f(a P) P => P(..a)
// file: a/a.sol
pub struct P(pub mut(crate) x int)
```

## NonExhaustiveMatch
The `match` does not cover every value: add the missing arms or `_`.
```err
f(a int) int => match a { 0 => 1 }
```
```ok
f(a int) int => match a { 0 => 1, _ => 2 }
```

## MutBindingInRefMode
A name bound through a reference cannot be `mut`.
```err
f(a &?int) { match a { .Some(mut n) => {}, _ => {} } }
```
```ok
f(a ?int) { match a { .Some(mut n) => {}, _ => {} } }
```

## MissingLifetime
A lifetime is left out that nothing decides.
```err
name() &str => "sol"
```
```ok
name() &'static str => "sol"
```

## UndeclaredLifetime
A type declares its lifetimes, after `&`.
```err
struct V&(x &'a int)
```
```ok
struct V&['a](x &'a int)
```

## SingleUseLifetime
A lifetime written once relates nothing: write the reference without it.
```err
f(x &'a int) int => *x
```
```ok
f(x &int) int => *x
```

## UnusedLifetime
A lifetime declared and not used.
```err
struct V&['a, 'b](x &'a int)
```
```ok
struct V&['a](x &'a int)
```

## LifetimeCount
The type has another number of lifetimes.
```err
struct V&['a](x &'a int)
f(v V&['a, 'a]) {}
```
```ok
struct V&['a](x &'a int)
f(v V&) {}
```

## MissingViewMarker
A view type, one that holds references, is written with its `&`.
```err
struct V&(x &int)
f(v V) {}
```
```ok
struct V&(x &int)
f(v V&) {}
```

## NotAView
A type that holds no references has no `&`.
```err
struct P(x int)
f(p P&) {}
```
```ok
struct P(x int)
f(p P) {}
```

## MutBorrowsView
A `&mut` cannot hold the view's own lifetime again.
```err
struct L&(s &str)
struct Q&(l &mut L&)
```
```ok
struct L&(s &str)
struct Q&(l L&)
```

## InfiniteSize
A type that holds itself by value has no size: put it behind a pointer.
```err
struct N(next N)
```
```ok
struct N(next *N)
```

## TypeTooLarge
A type larger than the target can address.
```err
struct B(a [4000000000000000000]u64)
f(b B) {}
```
```ok
struct B(a [4]u64)
f(b B) {}
```

## InstantiationTooDeep
Generic code that asks for ever larger types of itself.
```err
// file: main.sol
struct W<T>(x T)
g<T>(a T) { g(W(x: a)) }
pub main() { g(1) }
```
```ok
// file: main.sol
g<T>(a T) {}
pub main() { g(1) }
```

## UseMapForm
`.Some{..}` or `.Ok{..}` with nothing that handles the rest gives `()` or the error, so a block that gives another value was meant as a map: write `->Some{..}` or `->Ok{..}`.
```err
f(opt ?int) { x := opt.Some{it + 1} }
```
```ok
f(opt ?int) { x := opt->Some{it + 1} }
```

## UseAfterMove
A value is used after it was moved, on any path.
```err
take(s str) {}
f(s str) {
    take(s)
    take(s)
}
```
```ok
take(s str) {}
f(s str) {
    take(s.copy)
    take(s)
}
```

## MoveOutOfDrop
A part is moved out of a `Drop` type, which is not taken apart: borrow the part or `.copy` it.
```err
struct P(s str)
P::impl Drop { drop(&mut this) {} }
take(s str) {}
f(p P) { take(p.s) }
```
```ok
struct P(s str)
P::impl Drop { drop(&mut this) {} }
take(s str) {}
f(p P) { take(p.s.copy) }
```

## MoveOutOfBorrow
A value behind a reference cannot be moved out of it.
```err
struct P(s str)
take(s str) {}
f(p &P) { take(p.s) }
```
```ok
struct P(s str)
take(s str) {}
f(p &P) { take(p.s.copy) }
```

## CalledTwice
A closure that moves out of what it captures is used up by its first call.
```err
struct P(x int)
take(p P) {}
f() {
    p := P(x: 1)
    g := Fn{=> take(p)}
    g()
    g()
}
```
```ok
struct P(x int)
take(p P) {}
f() {
    p := P(x: 1)
    g := Fn{=> take(p)}
    g()
}
```

## BorrowConflict
A use at odds with a borrow that is still in use: a `&mut` is alone, and what is borrowed is not changed.
```err
f() {
    mut x := 1
    r := &x
    x = 2
    y := *r
}
```
```ok
f() {
    mut x := 1
    r := &x
    y := *r
    x = 2
}
```

## MoveWhileBorrowed
A value is moved while it is borrowed.
```err
take(s str) {}
f(s str) {
    r := &s
    take(s)
    n := r.len()
}
```
```ok
take(s str) {}
f(s str) {
    r := &s
    n := r.len()
    take(s)
}
```

## BorrowOutlivesValue
A reference is kept longer than what it refers to.
```err
f(a &int) &int {
    x := 1
    &x
}
```
```ok
f(a &int) &int => a
```

## LifetimeMismatch
The signature does not say that a value lives as long as is needed here.
```err
f(a &'a int, b &int) &'a int => b
```
```ok
f(a &'a int, b &'a int) &'a int => b
```

## MissingManifest
No `Sol.toml` is in the folder or in one above it, so there is no project: `sol init` makes one here, `sol new <folder>` in a
folder of its own, and `--project <folder>` names one that is elsewhere.

## InvalidManifest
`Sol.toml` is not TOML, or a key of it has no value of the right shape. `[info]` needs `name`, `kind` ("bin" or "lib"),
`version` (`major.minor.patch`) and `edition`.

## UnknownManifestKey
`Sol.toml` has a key or a table that means nothing, most often a misspelling. Nothing is ignored silently.

## UnsupportedManifestKey
`Sol.toml` asks for something `sol` cannot do yet, such as a dependency or a setting of a profile.

## BadCrateName
The name of a crate is how other crates import it, so it is an identifier: not a keyword, not `std`, and without `-`
(`my-app` is written `myApp`).

## KindMismatch
A `bin` needs `src/main.sol` with a `pub main`, a `lib` needs `src/lib.sol`.

## UnsupportedEdition
The only edition is "2026".
