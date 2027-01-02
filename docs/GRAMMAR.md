# sol grammar (v0 draft)

This is the reference for the parser rewrite. Every rule has examples that become tests:
`ok` examples must parse, `err` examples must produce a fault and never panic or hang.

- **[core]** is implemented in the first rewrite.
- **[later]** is parsed with a "not supported yet" fault, but the architecture must leave room for it.
- Notation: `a | b` choice, `[a]` optional, `a*` zero or more, `a+` one or more, `'x'` token,
  `UPPER` token class, `lower` rule. `sep(x, ',')` means `x (',' x)* [',']`.
- Source of truth for the lexical side: `tokenizer/src/token/{keyword,symbol,internal_type}.rs`.

---

## 1. Lexical rules

```
IDENT     = [A-Za-z_][A-Za-z0-9_]*   (not a keyword; `_` alone is DISCARD)
INT       = (digits | 0x.. | 0b.. | 0o..) [suffix]      (digits may contain `_`, also before the suffix, but do not end in one: `1_` is `BadNumberSeparator`; suffix is a numeric type name, `1u8`, `0xFFi64`, `1_000_u32`; 5.24)
FLOAT     = (digits '.' digits [exp] | digits exp) [suffix]     (`1.5`, `2e9`, `1.5e-3f32`; never `1.` or `.5`; `exp` is `e|E [+|-] digits`)
CHAR      = '\'' (char | escape) '\''
STRING    = '"' ... '"'                              // `\` + newline skips the newline and the leading whitespace of the next line
BYTES     = 'b"' ... '"'                             // byte string, type `[&'static]u8`
CSTRING   = 'c"' ... '"'                             // C string, type `&'static CStr`, NUL added (5.24)
RAW       = 'r' '#'* '"' ... '"' '#'*                  // raw string: no escapes, ends at `"` followed by the same number of `#` (also `br".."` and `cr".."`)
FARGS     = 'fstr"' ... '"'                          [later]  same body as FSTRING but lazy: a `std.fmt.FmtArgs&`, which borrows what is in its `{}` and allocates nothing (5.1)
                                                       (`f""` is Rust's `format!`, `fstr""` is `format_args!`)
FSTRING   = 'f"' ... '"'                        [later]  `{expr}` or `{expr:spec}` inside; `{{` and `}}` are literal braces; string literals may nest inside `{}`; `spec` is raw text up to `}` (`{x:?}` debug)
LIFETIME  = '\'' IDENT        (not closed by a second `'`; `'_` and `'static` included)
COMMENT   = '//' to end of line | '/*' ... '*/'       // block comments nest; a missing `*/` is `UnterminatedComment` (O144)
DOC       = '///' to end of line | '//!' to end of line          // doc comments, kept as tokens (see 5.11)
```

A `'` starts a **lifetime** when it is followed by an identifier that is *not* closed by another `'`: `'a`, `'_`, `'static`.
Otherwise it starts a char literal (`'a'`, `'\n'`). So `&'a int` is a lifetime and `'a'` is a char; the lexer decides with one
character of lookahead. `'static`, `'_` and `'This` (a view type's lifetime, 3.1) are reserved lifetime names and cannot be declared.

A `.` belongs to a number only if a digit follows it, so `1..3` is `1` `..` `3`. Tuple indexing (`t.0`, `t.0.1`) is lexed as `.` followed by INT; `0.1` after a `.` is a FLOAT token that the parser splits into two indexes, as Rust does (O179); a FLOAT with an exponent there (`t.0.1e5`) is no index. Comments produce no tokens; a `//` comment
ends at its newline, and a `/* */` comment that contains a newline counts as a newline for `nl_before`. Block comments nest
(`/* a /* b */ c */` is one comment). A `/*` without its matching `*/` is `UnterminatedComment`, reported at the `/*`; the comment
runs to `EndFile` (there is no line to recover at, unlike `UnterminatedString`).

Keywords: `as this crate where limit import pub mut copy const true false if for else match in is break return continue`
(plus `struct enum trait impl dyn type distinct unsafe extern` once those rules land; they must become keywords).
`new` is not a keyword: `new(v T) *T` is a prelude function (`alloc` level, 5.32) that puts a value on the heap; arrays are built with the array cast (`[dyn]int.[1, 2]`, 2.4).
`dbg`, `embedStr`, `embedBytes` and `here` are prelude functions, not keywords. `move` is contextual like `Fn`: a keyword only directly before `Fn{` (5.25). An `unsafe trait` has obligations the compiler cannot check; implementing it is written `Type::impl unsafe Trait {}`, like `impl const` (5.20, 5.31).
`task`, `spawn`, `async` and `await` are **keywords**, reserved now even though async code arrives later (5.22), so they cannot be used as names (`ReservedKeyword`). So is `implies`, reserved for the contracts of section 10, which wait until the compiler in sol runs (O177).
`fn let loop while self Self use mod` are **reserved and never used**: they exist so that Rust spellings are always recognised (7.1, `RustSpelling`); as a name they are `ReservedKeyword`.
Keywords are reserved everywhere, also as field and method names: Rust names such as `import`, `this` and `dyn` must be renamed.
`This` (the enclosing type) and `Fn` (before `{`, see 5.10) are contextual. `None`, `Some`, `Ok`, `Err` are ordinary identifiers (the prelude's variants).

Primitive types: `none never uint u8 u16 u32 u64 u128 int i8 i16 i32 i64 i128 f32 f64 bool char`. They are **reserved words**: they cannot be variables, parameters, fields or method names
(`uint` as a helper name is an error; write `uintLit`), but they can name a static method of their own type (`u8::max()`, 2.3).
`str` is **not** a primitive: it is a prelude type, `pub type str := distinct []u8` (the default, owned string; 3.3). Because it is an ordinary identifier
`str` is no keyword, but like every item name it cannot be shadowed by a local (4.1).

### 1.0 Token stream contract

The grammar is defined over a **forward-only token stream** that is produced lazily (see `PARSER_DESIGN.md`, section 3).
Two facts about every token matter to the grammar, and both come from the lexer:

- **`nl_before`**: true when at least one newline sits between the previous token and this one.
  **Newlines are not tokens.** A rule that says "a newline" means "the next token has `nl_before`".
- **Adjacency**: two tokens *touch* when the previous token's end offset equals this token's start offset
  (no whitespace or newline between them). Used only by the generics rule (5.2).

The stream ends with a single `EndFile` token. Lexical errors become an `Invalid` token plus a fault; they never stop the stream.

### 1.1 Negative numbers

The lexer **never** produces a negative literal. It emits `-` and the number separately.
The parser decides by position:

- `-` in **prefix** position directly followed by a numeric literal is a negative literal.
- `-` in **infix** position is always the binary operator.

```
ok   -1            // literal
ok   a-1           // a - 1
ok   a - 1         // a - 1
ok   a+-1          // a + (-1)
ok   a - -1        // a - (-1)
ok   -a            // unary minus
ok   - 1           // unary minus on 1 (same value, but written with a space it is not a literal)
```

### 1.2 Terminators and newlines

A statement **ends** at a `;`, at a `}` that closes the enclosing block, at `EndFile`, or **before a token that has
`nl_before`** (when the statement is complete). Rules:

1. A newline (a following token with `nl_before`) acts like `;` between statements.
2. `;` is only allowed (a) to separate two statements on one line (`a := 1; b := 2`) or
   (b) as the trailing `;` of the last expression of a block (`{ call(); }`), which turns it into a none
   statement (see 4.3). A `;` at the end of any other line, or after a declaration or assignment at the end of a
   block, is an error (`MisplacedSemicolon`); the statement is still parsed. A lone `;;` or a leading `;` is an
   error.
3. A newline is **ignored** (not a terminator) in these places:
   - after `,` (any list: args, params, array/struct/tuple/enum items)
   - after an opening `(` `[` and, inside an import group or a `match`, `{`
   - before a closing `)` `]` or list `}` **only if the previous token is `,`** (or the opener).
     So a trailing comma is optional on one line but required when the closer is on its own line (`Circle(int\n)` is an error).
   - before a `.` or `->` that continues an expression (`object\n.method()`). So a line that *starts* with `.` is always a continuation:
     an inferred variant `.Variant(..)` can never begin a statement or a block tail on its own line (write `return .Variant(..)` or `Type.Variant(..)`).
     Tuples are written `(a, b)`, so they do not start with `.` and have no such problem.
   - before a **binary-only** operator, one that has no prefix form: `||` `&&` `|` `^` `/` `%` `<<` `>>` `==` `!=` `<` `<=` `>` `>=` `**`.
     **Except `<`:** a line that starts with `<` starts a new statement or item, because only a cast to a type in angle brackets (`<&str>.(x)`, 2.4) and a head with generics
     in front (`<E: Serialize> [dyn]E::impl ..`, 2.3) begin with it. A comparison is never split before its `<`: break the line after it (`a <\n b`).
     Operators that also have a prefix form (`-` `+` `*` `&` `!` `..`) are never continued from the next line.
     `**` and `&&` stay binary-only here even though the parser splits them into two prefix operators inside a line (`unary`, 5; O145):
     a line that starts with `**` or `&&` always continues the previous one. A statement that starts with a double deref is written `*(*p) = 3`.
   - after a binary operator or `=` `:=` `=>` (an operator cannot end a statement)
4. A newline is **required** (or `;`, or the end of the block) after every statement.
5. `else` and `where` may be on the next line (`}\nelse`, `)\nwhere T: AutoClone`); inside a `where` clause a newline after `,` is ignored like in any list.
6. **Item lists in parentheses** are the exception to rule 3: the `( .. )` of `import ( .. )` (2.1) and `extern "C" ( .. )` (5.21) hold items, not a comma list.
   Inside them a newline **is** a terminator that separates the items (like statements in a block), a `,` may separate items on one line, and a newline before the closing `)` is
   allowed without a trailing comma. Inside one item (a group `{..}`, a parameter list) the ordinary list rules apply again.

```
ok   add(1,
         2)
ok   x := [1,
           2]
ok   obj
         .method()
         .other()
ok   total := a +
              b
ok   add(
         1,
         2,
     )
err  add(
         1,
         2
     )                // newline before `)` without a trailing comma
ok   import (
         crate.a
         crate.b.{c, d}
     )                // item list (rule 6): newlines separate, no comma before `)`
ok   extern "C" (
         abs(x i32) i32
         max(a i32, b i32) i32
     )
ok   ready := a > 0
         && b > 0
         || c         // leading binary-only operators continue the line
err  total := a
         + b        // second line is the unary-plus statement `+ b`: error in `+ b`, not in the first line
```

---

### 1.3 source text [core]

- A source file is **UTF-8** (`InvalidUtf8` otherwise). A byte order mark at the very start is skipped. Lines end with `\n` or `\r\n`; a lone `\r` is `BareCarriageReturn`. A NUL character is `NulInSource`.
- **Identifiers are ASCII** (the `IDENT` rule): any other character outside a string, char or comment is `NonAsciiIdentifier`, with the character named. Strings, chars and comments hold any Unicode scalar value. Unicode **bidirectional control characters** in a comment or string are the lint `BidiControl`, outside them a fault, because they can make code read differently from how it parses.
- Tabs are whitespace (they count as one column; `sol fmt` turns them into 4 spaces). Diagnostics count columns in Unicode scalar values and also give the byte offset.
- There is no limit on file size; a nesting depth above 256 (blocks, parentheses, brackets) is `TooDeeplyNested` so a hostile file cannot overflow the parser's stack.


## 2. Items

```
file        = (item terminator*)*
item        = [attribute*] ( import | function | method_block | cast | global | type_decl | struct | enum | trait | extern_block )
vis         = 'pub' | 'pub' '(' 'crate' ')'           // no modifier = the package (all files of one folder)
mut_vis     = 'mut' [ '(' 'crate' ')' ]               // fields: `mut` = assignable wherever readable, `mut(crate)` = in the crate (default: the package); assigning implies reading (2.6)
```

A file may start with inner attributes `#![name]` / `#![name(args)]` that apply to the whole file (`#![if(test)]` makes the file test-only).

**Packages.** A package is a folder: every `.sol` file in it is one module and shares one namespace, there is no `mod` item and no inline module.
An import path names folders, never files (`crate.net.{Tcp}` is the folder `src/net/`); files of one folder never import each other.
**Visibility has three levels:** no modifier = **the package** (every file of the folder), `pub(crate)` = the whole crate, `pub` = everyone.
There is no file level: how a package is split into files never changes what is visible, so splitting or merging files never needs a modifier changed.
Two items with the same name in one package are a fault (`DuplicateItem`); there is no overloading. A helper or type that only one function needs can be declared in its body (4.5), and a type that belongs to another type can be its member (2.11).
The same holds for **members**, per owner (O147): two fields, two variants or two trait items of one name are `DuplicateItem`, and so are two methods of one name on one type,
also when they sit in different method blocks or files. A variant and a method of one name on one enum are `DuplicateItem` too (`E.A` could be either); a field and a method may share a name (5.26, O180).
Imports are not items: an import without `pub`/`pub(crate)` binds its names in the importing file only (2.1), and one in a body only in its block (4.5).

**Packages have no visibility.** Every package (folder) of a crate can be named from anywhere, also from other crates (`extern.lib.parser.detail`); only items carry visibility, so there is
nothing like Rust's `pub mod` / `mod` to declare. What a user of a crate can reach is decided per item, and a facade is built with a widening re-export (2.1): the item stays `pub(crate)` in its
own package and a `pub import` publishes it under the path the crate wants. There is deliberately no package privacy **inside** a crate (Rust's private `mod detail`): the crate is one unit of code
ownership. The **encapsulation boundary is the package**: a type whose fields carry an invariant (an `unsafe` one especially) goes in a child package of its own, where only its
methods can touch the fields; making a package costs one folder. A part that needs a harder boundary becomes its own crate.

**Test files.** A file whose name starts with `test_` (`test_lexer.sol`) is a **test file**; no attribute is needed. Every `.sol` file under the crate-root folder `tests/` is a test file too.

- A test file is part of its package (a `tests/` folder is a package of its own) and sees every item of the package. Its own items form a **layer above the package** (O180): the test files of the package share it and see each other's items, the normal files never see it.
  So a helper `line` in `test_ledger.sol` does not make a local `line` in `ledger.sol` a `ShadowedName`; inside test files, 4.1 applies to both layers. A test item with the name of a package item, or of another test item of the package, is `DuplicateItem`, reported on the test item.
  A black-box test (`tests/`, or any test file in another package) sees only `pub` items, like any outside user.
- A folder `src/tests` is an ordinary package, until there is also a `tests/` folder beside `src/`: both would be the package `tests`, which is `DuplicatePackage`.
- A function marked `#[test]` is a test; other functions in a test file are helpers. Test files may declare their own types and helpers, which only test files can use: those of the package, and, when `pub`, those of the crate's other packages (below).
- Normal builds skip test files entirely (they are not even parsed); non-test code that names an item of a test file is a fault (`TestItemInNormalCode`). `#![if(test)]` is therefore not needed in a test file.
- Test files cannot be imported by name (files are never imported, see above); shared test helpers live in a test file of the same package.
- A `pub` item of a test file is visible to the test files of **other packages of the same crate** (`import crate.parser.{Run, run}`), never to normal code and never to other crates.

```
// src/lexer/test_lexer.sol
#[test]
numbersLex() { assertEq(tokens("1 2").len(), 3) }
```

An item may appear at file level. **Functions, structs, enums, type declarations and imports may also be declared inside a body** (4.5),
and **structs, enums and type declarations inside the block of a type** (2.11).

### 2.1 import [core]

```
import      = [vis] 'import' ( import_path | '(' sep(import_path, terminator|',') ')' )      // `pub import` re-exports
import_path = root ( segment_chain | '.' group ) [ 'as' IDENT ]
            | '.' ( IDENT [ segment_chain ] | group ) [ 'as' IDENT ]             // a child of the current package: `.net`, `.detail.{Parser}`
            | IDENT [ 'as' IDENT ]                                       // an external crate by its name alone: `json.parse(..)` after it
root        = 'crate' | IDENT                    // crate root | external crate
segment_chain = '.' IDENT ('.' IDENT)* [ '.' ( group | '*' ) | group ]
group       = '{' sep(group_item, ',') '}'
group_item  = ( '*' | IDENT | IDENT segment_chain | IDENT '.' group ) [ 'as' IDENT ]       // `*` = every public item of the package; an IDENT is a package or an item (never both, 5.43)
```

A group item may itself be a package path with its own group, so items and child packages mix:

```
ok   import crate.a
ok   import .net
ok   import crate.a as b
ok   import crate.a.{x, y as z}
ok   import crate.{A, B}                    // group directly after the root
ok   import json                            // the external crate itself, its root package
ok   import crate.a.*                       // glob
ok   pub import .visualize                  // re-export
ok   import crate.{a, a.{function, package.{name}}}      // package `a` itself, then its item `function` and its child package `package` with item `name`
err  import crate.a.{this, function}                   // `this` is no group item: write `import crate.{a, a.{function}}`
ok   import (
         crate.a
         crate.b.{c, d}
     )
err  import                   // missing path
err  import crate.            // dangling dot
err  import crate.a.{}        // empty group
err  import crate.a.*.b       // `*` ends the path
```

Semantics (resolver, not parser): a segment followed by `.` is a package; the last segment is an item or a package (`import .net`, then `net.connect()`).

**One block for several imports.** Two or more imports in a row are the warning `SeparateImports`, one for the whole run, whose fix writes them as one `import ( .. )`.
A run is imports of the same visibility with at most blank lines between them; an `import ( .. )` in it counts as one import. A comment, an attribute or another item
ends the run, so imports can be kept apart on purpose. The fix is safe (7.1): the meaning stays the same. It is a matter of style, so it stays a warning at every strictness level (12.3).

```
ok   import crate.ptr.Ptr                   // SeparateImports (warning): write one block
     import crate.collections.DynArray
ok   import (                               // no warning
         crate.ptr.Ptr
         crate.collections.DynArray
     )
ok   import crate.ptr.Ptr                   // no warning: the visibility differs
     pub import .visualize
```

**Re-exports may widen visibility.** A `pub` or `pub(crate)` import creates a new path to the item, and that path has the **visibility of the import**, not of the item:
`pub import .detail.{Parser}` in package `parser` makes `lib.parser.Parser` public even when `Parser` is declared `pub(crate)` in `parser/detail`. The original path keeps the item's own
visibility, so `extern.lib.parser.detail.Parser` stays `PrivateItem` for other crates. Rules:

- The importing file must be able to see the item (`PrivateItem` otherwise): a package-level item can only be re-exported from its own package.
- A re-export never narrows: a `pub(crate) import` of a `pub` item only adds a crate-wide path, the item stays `pub` on its own path.
- A glob `pub import .detail.*` re-exports exactly the items the importing file can see, each with the import's visibility.
- Docs list a widened item under its re-export path. A `pub` item that is also re-exported elsewhere is the lint `DoubleExport` (it is reachable two ways; make it `pub(crate)`).
- Re-export chains follow the same rule at every step; a cycle is `ImportCycle` (resolve).

```
// parser/detail/core.sol
pub(crate) struct Parser(src str)
// parser/api.sol
pub import .detail.{Parser}                 // public as `lib.parser.Parser`
// another crate that depends on `lib`
ok   import lib.parser.{Parser}             // the re-export: public
err  import lib.parser.detail.{Parser}      // PrivateItem: on its own path `Parser` is only `pub(crate)`
ok   p := extern.lib.parser.Parser.make(src)
```

### 2.2 function [core]

```
function    = [attribute*] [vis] [modifier] IDENT [generics_def] '(' params ')' [type] [where_clause] body
modifier    = 'const' | 'unsafe'           // `unsafe` fns can only be called in `unsafe` (5.12); `async` joins later (5.22). There is no `mut` modifier: a function is not a binding
params      = sep(param, ',')
param       = [attribute*] [ 'mut' ] IDENT type            // required; `mut` makes the local binding mutable
            | [attribute*] [ 'mut' ] IDENT type '=' expr   // optional, must come after all required params
body        = block | '=>' expr
```

The return type is optional and defaults to `none`. Optional parameters must follow required ones.

**No `fn` keyword.** A definition can only be confused with a call **inside a body**, where a nested function (4.5) and a call both start with `name(`. At file level and in a
method block only items stand, so `name(` always starts a definition there; in a body the parser decides by the token after the matching `)` (section 6, rule 5): a body, `=>`,
`where` or a return type makes it a definition. A call is never followed by a block, so `f(x) { .. }` is always a definition (and `MissingParamType` without a type).

```
ok   add(a int, b int) int { a + b }
ok   add(a int, b int) int => a + b
ok   const add(a int, b int) int => a + b
err  mut add(a int, b int) int => a + b                        // no `mut` modifier on a function (O118)
ok   add<T>(a T) T where T: Display => a
ok   add<T: Display + Clone>(a T) T => a
ok   pub(crate) const add(a int, b int) int => a + b
ok   greet(name str, loud bool = false) { print(name) }       // return type omitted = none
ok   scale(v int, by int = 2) int => v * by
ok   fill(mut buf [dyn]u8, n uint) [dyn]u8 { buf.push(0); buf }
ok   open(path impl Into<Path>) Res<File, IoError>  // argument-position `impl Trait` (3)
err  add(a int, b = 1, c int) int => a                         // required after optional
err  add(a, b) int => a                                        // MissingParamType: parameters need types
err  add(a int) int                                            // missing body
```

### 2.3 methods [core for `::name`, later for trait impl]

```
type_head     = [ array_prefix ] path [ generics_def [ '.' IDENT ] ] [ '&' '[' sep(LIFETIME, ',') ']' ]   // `Map<K, V>.Entry` heads a member type (2.11); `Entry<T>`, `Pair&['a, 'b]`: the head is where the generics and lifetimes of the block are declared
              | generics_def [ array_prefix ] IDENT         // generics in front, only when the type is a bare parameter or an array of one: `<T: Bound> T`, `<E: Serialize> [dyn]E` (O181: below)
array_prefix  = '[' ( 'dyn' | '&' | '..' | '_' | INT | ε ) ']'     // `[dyn]Fault::..` adds methods to `[dyn]Fault` (Vec<Fault>), `[]T`, `[&]T`, `[3]T`, `[..]T` likewise
method        = [vis] [modifier] type_head '::' IDENT [generics_def] '(' [self_param ','] params ')' [type] [where_clause] body
self_param    = [ 'mut' ] 'this' | '&' [LIFETIME] [ 'mut' ] 'this'     // `mut this` consumes and rebinds, `&'a this` names the lifetime
method_block  = type_head '::' [where_clause] '{' ((method_in_block | [vis] assoc_const | cast_in_block | trait_impl) terminator*)* '}'
method_in_block = [vis] [modifier] IDENT [generics_def] '(' [self_param ','] params ')' [type] [where_clause] body
method_block_body = '{' ((method_in_block | [vis] assoc_const | cast_in_block | trait_impl | member_type) terminator*)* '}'      // the block attached to a struct or enum (2.6, 2.7)
member_type   = [attribute*] ( struct | enum | type_decl )                                    // only there, see 2.11
cast_in_block = [vis] [modifier] 'This' '.' ( [generics_def] '(' [ IDENT type ] ')' | '[' IDENT type ']' ) body      // see 2.4
trait_impl    = type_head '::' impl_def                                                      [later]
              | inside a method_block: impl_def                                              [later]
impl_def      = 'impl' [generics_def] [modifier] type [where_clause] ( '{' (method_in_block | assoc_type_impl | assoc_const)* '}' | method_in_block )
              | 'impl' [modifier] '(' sep(type, ',') ')' '{' '}'                              // stacked marker impls
                // `type` is the trait with its arguments: `impl From<X>{..}`; the `modifier` (`const`) applies to the whole impl;
                // the compact form without braces is only for a trait that has exactly one required method (provided methods keep their defaults, so `impl Len len(..) => ..` is compact);
                // `impl<E> From<E>{..}` declares extra generics for this one impl (types and consts; lifetimes never, 3.1);
                // the stacked form lists several traits that have **no required method** (marker traits and traits whose methods all have defaults), the braces stay empty
assoc_type_impl = 'type' IDENT ':=' type                       // `type Output := int` inside an impl
assoc_const   = 'const' IDENT type [ '=>' expr ]               // associated constant of a trait (a default value is optional), its value inside an impl, or a constant of the type itself in a method block: `S::{ pub const N u8 => 3 }` (5.13)
```

**Generics in front of a head** (O181). A head with generics in front works for an `impl` (`<E: Serialize> [dyn]E::impl ..`, `<T: Debug> T::impl ..`) and, **in `std` only**, for a
method block on an array type: `<T> [..]T::{ pub contains(&this, x &T) bool => .. }`, `<T: Ord> [..]T::{ pub sort(&mut this) {..} }`. Another crate that writes such a block is
`ForeignInherent`: it would add inherent methods to every slice of the program, and a later `std` could clash with them; it writes a trait and `<T> [..]T::impl ..` instead.
A block on an array of a concrete element of the crate's own stays allowed (`[dyn]Fault::{..}`, `[..]Fault::{..}`). A bare parameter heads only an impl: `<T> T::{..}` as a
method block is `BlanketInherent` everywhere, `std` included, so no crate gives every type an inherent method.
The methods every array shares are written once, on `[..]T`, as Rust writes `impl<T> [T]`; method lookup reaches them from `[N]T`, `[]T`, `[dyn]T` and `[&]T` (5.26). Only what
needs the owner (`push`, `insert`, `drain`, `clear`) is on `[dyn]T`.

Generic definitions with constraints are shared with functions (see 3). Methods also take `[generics_def]` after the name and an optional `where_clause` before the body.

```
ok   u8::max() u8 => 255
ok   Data::value(&this) int => this.value
ok   Data::set(&mut this, v int) { this.value = v }
ok   Data::{
         value(&this) int => this.value
         set(&mut this, v int) { this.value = v }
     }
ok   Data::{ a() {}; b() {} }
ok   Entry<T>::{ orInsert(this, default T) &'This mut T => ... }    // `Entry<T>&` is a view type (3.1); naming its lifetime: `Entry<T>&['a]::{ .. &'a mut T .. }`
ok   <E: Serialize> [dyn]E::impl Serialize { .. }                  // impl for every `[dyn]E` whose `E` is `Serialize`
ok   <T: Deserialize&'static> T::impl DeserializeOwned {}          // a blanket impl: the head is a bare parameter
err  <T> Entry<T>::{ }                                             // a named type declares its generics after the name
ok   DenseMap<I: DenseMapIndex, T>::where T: Default {
         getOrDefault(&this, index I) T => ...
     }
ok   Wrapper<T>::impl From<T>{ This.(v T) => This(v:) }
ok   Counter::{ consume(mut this) uint { this.n += 1; this.n } }
ok   Span::impl const Len len(&this) uint => this.size    // compact impl: one method, no braces; `const` is on the impl
ok   Data::{
         impl const Len len(&this) uint => this.size
         impl AutoClone{}
     }
ok   Data::impl(Debug, Clone, AutoClone, PartialEq, Eq, Serialize, Deserialize) {}      // stacked marker impls: same as seven `impl X{}`
ok   Data::{
         impl(Debug, Clone) {}
         value(&this) int => this.value
     }
ok   MolFault::impl<E: Into<MolFaultKind>> From<E>{ This.(e E) => This(kind: e.into(), ..) }     // extra generics on one impl
ok   [dyn]Fault::impl Report { report(&this) str => ... }       // array type as the head
err  Data::impl(Len) {}              // `Len` has a required method: it needs a body (`impl Len len(..) ..`)
err  Data::impl() {}                 // empty list
err  Data::impl(Debug) { x() {} }    // the stacked form has an empty body
```

A stacked impl is shorthand: `impl(A, B) {}` means `impl A{}  impl B{}`, each checked on its own (a trait with a required method is `MissingTraitMethod`).
`impl(` can only start a stacked impl (a trait bound is never a tuple), so there is no ambiguity with `impl Trait`.

A method block may be written for a type declared in **another package of the same crate** (its methods are visible per their own `vis`, and the duplicate-name rule of "Packages" still applies);
across crates only a trait impl is allowed when the trait or the type belongs to the current crate (Rust's orphan rule).
The orphan rule looks **through plain aliases** (O148): `type Local := extern.lib.Foreign` is still `Foreign`, so a method block or trait impl on `Local` is judged as one on `Foreign`
(`OrphanMethod`). A `distinct` type (2.10) is a new type of this crate and may take any method or impl.

Constructors are ordinary **static** functions (no `this` parameter) called `Type.name(args)` (5.3): `Parser.make(src, file)`. There is no `new` method;
`This.(x)` is the single-argument cast/constructor (2.4) and `This.()` the default one.

### 2.4 type casts [later]

```
cast_use  = cast_type '.' '(' [expr] ')'   // int.('a')  converts; int.() is the default value
cast_type = path [ generics_use ] [ view_use ] | array_type | '<' type '>'      // `Token&.(x)`: a view type keeps its `&` (3.1); a type that does not start with a name is written in angle brackets: `<&int>.(x)`, `<*int>.()`, `<&'static str>.(e)`
cast_def  = [vis] [modifier] type_head '::' 'This' '.' [generics_def] '(' [ IDENT type ] ')' body      // generics come from the head (`Wrapper<T>::This.(v T)`) or from the cast itself (`Kind::This.<F: Into<Other>>(v F)`)
array_cast_def = [vis] [modifier] type_head '::' 'This' '.' '[' IDENT type ']' body   // defines `List.[1, 2, 3]`; `type` is the element type T; the parameter has the type `impl IntoIterator<T>`, see below
```

At most one parameter: `This.(x)` converts, `This.()` is the default value. Inside a method scope `This` is the enclosing type (Rust's `Self`).

**Casts to types that do not start with a name.** In expression position `&int.(x)` is the borrow of the cast `int.(x)`, and `*`, `&mut`, `?` and `(` are prefix operators or grouping too. So a cast to a reference, pointer,
option, tuple, `dyn`, `impl` or `extern "C" Fn` type writes the type in angle brackets: `<&[..]u8>.(&text)`, `<*int>.()`, `<?Mode>.(m)`, `<&'static str>.(Symbol.Plus)`, and the function value `<*int>.` (O14).
An expression never starts with `<` otherwise, so the parser decides on the first token. Named types and array types keep the short form (`int.(x)`, `List<int>.[1, 2]`, `[dyn]u8.()`). The casts that exist follow the ordinary rule:
an impl must provide them, so `<&int>.()` is a missing-impl fault (`&int` has no default), while `<&[..]u8>.(&text)` (the `distinct` base cast, 2.10) and `<&dyn Shape>.(&circle)` (5.18) exist.
A cast may also be defined inside a method block (`cast_in_block`, 2.3), where the `type ::` prefix is implied.

```
ok   x := int.('a')
ok   z := int.()
ok   Data::This.(name str) => This(name:, ..)
ok   Data::{
         This.(name str) => This(name:, ..)
         This.() => This(name: str.EMPTY, ..)
         value(&this) int => this.value
     }
ok   Kind::This.<F: Into<Other>>(v F) => This.Other(v.into())      // a generic cast: `F` is inferred at the use site
err  Data::This.(a int, b int) => ...        // only one parameter
```

An **array cast** lets a type be built from an array literal: `List<T>::This.[array T] => This.fromIter(array)` makes `List<int>.[1, 2, 3]` and `x := List.[1, 2, 3]` legal
(the use side is `type '.' '[' sep(expr, ',') ']'` in 5.7). In `This.[array T]`, `T` is the **element type** and the parameter `array` has the type `impl IntoIterator<T>`.

`Len` is the prelude trait of everything with a length, with two provided methods:

```
pub trait Len {
    len(&this) uint
    isEmpty(&this) bool => this.len() == 0
    isNotEmpty(&this) bool => this.len() != 0
}
```

Every array type (`[N]T`, `[..]T`, `[&]T`, `[dyn]T`, `[]T`) has a builtin inherent `len() uint` and implements `Len` through it, so `isEmpty` and `isNotEmpty` come from the trait.
`str` is `distinct`, so it does not get the builtin: the prelude writes `str::{ len(&this) uint => <&[..]u8>.(this).len() }` and `impl Len`.

An array literal does not have to know its size at compile time, so the caller hands the cast whichever value fits the literal:

- a plain list `List.[1, 2, 3]` passes a `[_]T` (fixed length, known at compile time);
- a generator over a value with `Len` (`List.[for i in runtimeNumber => i]`, a list, a range) passes a compiler-made iterator that stores the **runtime** length and the iterator state;
- a generator over a plain iterator (`List.[for c in text.chars() => c]`, a stream) passes an iterator whose length is unknown.

**There is one array cast.** A type that wants the exact size asks the source instead of declaring a second cast: `array.intoIter().sizeHint()` gives `(lower uint, upper ?uint)` as in Rust, and it is
exact (`Some(lower)` as the upper bound) for a literal and for a generator over a value with `Len`. So a `[]T` reserves exactly when it can and otherwise collects through a growing buffer; no source is rejected.
The compiler specialises on the concrete type, so the fixed case keeps its compile-time size and the size check folds away.

```
ok   List<T>::This.[array T] => This.fromIter(array)       // `array` is `impl IntoIterator<T>`
ok   chars := [dyn]char.[for c in source.chars() => c]     // iterator source
ok   boxed := []char.[for c in source.chars() => c]        // also fine: unknown length, collected and then sized
ok   y := List<int>.[1, 2, 3]
ok   z := List<int>.[for i in runtimeNumber => i]          // generator: same cast, exact size hint
ok   List<T>::{
         This.[array T] => This.fromIter(array)
     }
err  List<T>::This.[array T impl Len] => ..                 // one array cast: read the length from `sizeHint()`
```

### 2.5 global [core]

```
global = [vis] 'const' IDENT [type] ':=' expr        // globals are always const
```

```
ok   const GLOBAL := 1
ok   const LIMIT u8 := 10
ok   pub const MAX u8 := 10
err  mut GLOBAL := 1              // a global cannot be mut
err  GLOBAL := 1                  // a global needs `const`
err  const (a, b) := pair         // PatternInConst: a package constant has one name
err  const N := 4; f(xs [N]u8)    // MismatchedTypes: `N` is an `int` and a length is a `uint`, write `const N uint := 4`
```

### 2.6 struct [later]

```
struct      = [vis] 'struct' IDENT [generics_def] [ view_def ] '(' sep(field, ',') ')' [ '::' method_block_body ]     // `&`: a view type (3.1)
field       = [attribute*] [vis] [ mut_vis ] IDENT type [ '=' expr ]        // `name type`, never `name: type`
```

```
ok   struct Data(
         text str,
         mut(crate) value int = 1,
         pub condition bool = true,
     )::{ value(&this) int => this.value }
ok   struct Point(pub mut x f64, pub mut y f64)          // read and assigned everywhere, other crates too
ok   struct Count(pub(crate) mut(crate) n int)           // RedundantVisibility (warning): `mut(crate)` already makes `n` readable in the crate
```

- **Assigning to a field.** `place.field = v` needs a mutable place (a `mut` binding, `&mut`, `&mut this`) **and** permission to assign: code in the package that declares the struct may always assign its fields, other code in the crate needs the field's `mut(crate)`, and code in other crates its `mut` (`pub mut x int`: assignable wherever it is readable). Without them a field cannot be assigned there, whatever its `pub` says (`AssignToPrivateField`); `pub` / `pub(crate)` alone govern reading. Fields, like items, are readable in the whole package by default.
- **Assigning implies reading** (O189): `mut(crate)` also makes the field readable in the crate, so no field is assignable where it cannot be read. A visibility that `mut` already gives is the warning `RedundantVisibility`, whose safe fix (7.1) removes it: `pub(crate) mut(crate) n int` is `mut(crate) n int`, and a `mut` on a field without `pub` adds nothing, as the package may assign it anyway.

  | written | read | assign |
  |---|---|---|
  | `x int` | package | package |
  | `mut(crate) x int` | crate | crate |
  | `pub x int` | everywhere | package |
  | `pub mut(crate) x int` | everywhere | crate |
  | `pub mut x int` | everywhere | everywhere |
  Struct literals are not assignments: `Item(name:, qty:, ..)` may name any field the code can see.
- **Building and taking apart.** A struct is built with named arguments, like a call: `Data(text:, value: 2, ..)` (5.7), and destructured the same way: `Data(text:, ..) := d` (4.1).
  Every field is named; there are no tuple structs.

### 2.7 enum [later]

One data type covers C-like enums and tagged unions: a variant may carry a payload, a value, both or neither. There is no `union` keyword (O111).

```
enum      = [vis] 'enum' IDENT [generics_def] [ view_def ] [ 'as' type ] '(' sep(variant, ',') ')' [ '::' method_block_body ]     // `&`: a view type (3.1)
variant   = [attribute*] IDENT [ payload ] [ '=' expr ]
payload   = '(' sep([attribute*] type, ',') ')'                  // tuple-like: `Circle(int)`
          | '(' sep([attribute*] IDENT type, ',') ')'            // struct-like: `Rect(w int, h int)`, written like a parameter list, built and matched by name (5.8)
```

Inside a payload an `IDENT` followed by a type start (as in section 6 rule 2, except a `(` that touches the name: `Fn(int)` is a type) is a field name, like a parameter; otherwise the item is a type.
A variant names all its fields or none (`MixedPayloadFields`).

The trailing comma is optional **unless the closer is on a new line** (the list rule of 1.2).

```
ok   enum Mode (Fast, Slow)                                         // no payloads, no values
ok   enum Shape (Empty, Circle(int), Rect(w int, h int))            // a tagged union
ok   enum Shape (
         Circle(int),
         Rect(
             w int,
             h int,
         ),
     )
ok   enum Color as u8 (Red = 1, Green, Blue = 4)                    // Green is 2
ok   enum Symbol as &str (Plus = "+", Minus = "-", Arrow = "=>")     // `&str` here is `&'static str` (values are constants)
ok   enum Packet as u8 (Ping(u16) = 7, Data([dyn]u8))               // payloads and values: Data is 8
ok   enum Event as &str (Click(Point) = "click", Key(char) = "key")
err  enum Shape (Circle(int
     ))                                                            // newline before `)` without a trailing comma
err  union Shape (Empty)                                           // `union` is not a keyword: write `enum`
err  enum Shape (Rect(w int, int))                                 // MixedPayloadFields
```

**Values (`as T`).** `as T` gives every variant a **constant value of type `T`**: an integer type, `char`, `bool` or `&'static str`. Values are compile-time constants, so a reference in `T` is always `'static`: `as &str` means `as &'static str` (both spellings are fine; another lifetime is `NonStaticEnumValue`). `= expr` is a constant expression of type `T`, evaluated at compile time; a value is
a constant like `const X T := expr` (2.5, 5.19): inlined at each use, or one value with one address when `T` is `Static`. Two variants with the same value are `DuplicateEnumValue`.

- **Integer `T`: the value is the tag.** The variant is stored in memory as its value, in a `T`, so `enum Color as u8` is one byte holding `1`, `2` or `4`, and a payload follows the tag. This is what makes a payload-free
  integer enum the same thing as a C enum (5.21). A left-out value is the previous value plus one, starting at `0`; a value that does not fit `T` is `LiteralOutOfRange`.
- **Any other `T` (`char`, `bool`, `&str`): the values are a table.** The tag stored in memory is chosen by the compiler; the values live in a constant table next to the type. Every variant needs a value (`MissingEnumValue`).
- **Without `as`** a variant has no value, and the tag is chosen by the compiler.
- **Conditional variants.** A left-out value depends on the variant before it, so a variant with `#[if(..)]` (PROJECT.md 3) must have an explicit value, and so must the variant after it (`ConditionalImplicitValue`);
  otherwise the numbering would differ between targets and features. This holds for `#[bitflags]` too (2.8).

**What every enum gets** (from the prelude, through reflection, 5.13; a hand-written impl replaces any of these, rule 4 of 5.14):

| | meaning |
|---|---|
| `T.(e)`, `T.(&e)` | the value of `e`'s variant as a total cast (2.4): `u8.(Color.Blue)` is `4`, `<&str>.(&event)` is `"key"` (a `&'static str`). From `&e` it does not consume `e`. Only with `as T`. |
| `Enum.tryFrom(x)` | the variant whose value is `x`, as `?Enum`; only with `as T` and when **no** variant has a payload (`TryFromPayloadEnum` otherwise: use `Tag<Enum>.tryFrom(x)`). For `as &str` the parameter is a `&str` of any lifetime. |
| `Enum.VARIANTS` | constant `&'static [..]Enum` of every variant in declaration order (a loop over it gives `&Enum`); only when no variant has a payload |
| `Tag<Enum>` | the tag type of the enum (below) |

**Tags.** `Tag<E>` is a prelude type that the compiler makes for every enum `E`: the variant without its payload. It is `AutoClone`, `Eq`, `Hash`, `Ord` (declaration order) and `Debug` (prints the variant name), and has
the layout of `T` for an integer `as T` enum. `Tag<E>.(&e)` (or `Tag<E>.(e)`) gives the tag of a value, `Tag<E>.VARIANTS` lists every tag, `tag.name() &'static str` is the variant name, and with `as T`
`T.(tag)` is the value and `Tag<E>.tryFrom(x) ?Tag<E>` finds the tag of a value. Because `Tag<E>` is a prelude generic and not a member of `E`, a variant called `Tag` (or `Value`) does not clash with anything.

```
ok   one := Event.Click(origin)
ok   same := Tag<Event>.(&one) == Tag<Event>.(&Event.Key('a'))          // false: the variants differ, payloads are ignored
ok   name := <&str>.(&one)                                              // "click", a `&'static str`
ok   tag := Tag<Event>.tryFrom("key")                                   // Some(Key's tag)
ok   mode := Color.tryFrom(raw)                                         // ?Color
err  e := Event.tryFrom("key")                                          // TryFromPayloadEnum: Key needs its payload
err  enum Op as &str (Add = "+", Plus = "+")                            // DuplicateEnumValue
err  enum Op as &str (Add)                                              // MissingEnumValue
err  enum Op&['a] as &'a str (Add = "+")                              // NonStaticEnumValue: enum values are constants, always `'static`
err  enum Op as f64 (A = 1.0)                                           // `as` needs an integer, char, bool or &str
err  enum Pin as u8 (Low, #[if(debug)] Probe, High)                     // ConditionalImplicitValue: give Probe and High values
```

An `as &str` enum is also `Display` and prints its value (`f"{Symbol.Plus}"` is `+`); other enums print the variant name.
There is deliberately no `#[str("..")]`-per-variant attribute and no separate string-enum trait: `as &str` is the one way to give an enum its text. The values are for code and FFI only: serialization
always uses the variant names (5.13).

### 2.8 bit flags [later]

`#[bitflags]` on an enum with an integer `as` type makes its variants **single bits** and gives the type a set: the prelude `Flags<E>`.

```
#[bitflags]
enum Perm as u8 (Read, Write, Exec, Admin = 1 << 7)        // 1, 2, 4, 128

pub const READ_WRITE Flags<Perm> := Perm.Read | Perm.Write  // a named combination is a constant of the set, never a variant
```

- **Values.** A left-out value is `1` for the first variant and the previous value `<< 1` after it. Every value must be exactly one bit (`NotOneBit`) and distinct (`DuplicateEnumValue`), and fit `T` (`LiteralOutOfRange`).
  Variants have no payload (`BitflagsPayload`), and the `as` type must be an integer (`BitflagsNeedsInteger`). The `#[if(..)]` rule of 2.7 applies.
- **The enum stays an enum.** A `Perm` holds exactly one variant, so `match` on it is exhaustive over the variants as for any enum. Combinations never have the type `Perm`.
- **`#[bitflags]` is the implementation.** The attribute implements the prelude trait `BitFlags` for the enum; a hand-written `impl BitFlags` is `ManualBitFlags`, so the numbering and the impl are always visible on the declaration.
- **`Flags<E>`** is a `distinct` set over `E`'s integer type. `a | b` on two `E` values (or a set and a value) gives a `Flags<E>`; the set has `|`, `&`, `^`, `!` (flips the known bits only), `==`, `has(e)`, `hasAll(f)`,
  `hasAny(f)`, `insert(e)`, `remove(e)`, `isEmpty()`, `iter()` (the known set bits as `E`, in declaration order), `Flags<E>.NONE`, `Flags<E>.ALL` (every known bit), `Flags<E>.(e)` (one variant) and `T.(flags)` (the raw bits).
- **Unknown bits are kept** (like Rust's `from_bits_retain`): `Flags<E>.(raw T)` keeps every bit, unknown bits survive `|`, `&` and writing back, and `iter`, `has` and `Debug` only see the known ones.
  `Flags<E>.truncate(raw)` clears the unknown bits, and `Flags<E>.tryFrom(raw)` is `None` when there are any. So every bit pattern is a valid `Flags<E>`, and it is FFI-safe in every position (5.21).
- **Serialization** writes the names of the known set bits as a sequence (unknown bits are not written).

```
ok   p := Perm.Read | Perm.Write
ok   if p.has(.Write) { save() }
ok   for perm in p.iter() { print(perm) }
ok   bits := u8.(p)                                          // 3
ok   all := Flags<Perm>.(raw)                                // unknown bits kept
err  #[bitflags] enum Bad as u8 (A = 3)                      // NotOneBit
err  #[bitflags] enum Bad as &str (A = "a")          // BitflagsNeedsInteger
err  q Perm := Perm.Read | Perm.Write                        // the combination is a `Flags<Perm>`, not a `Perm`
err  Perm::impl BitFlags {}                                  // ManualBitFlags: write `#[bitflags]` on the declaration
```

### 2.9 trait [later]

```
trait   = [vis] ['unsafe'] 'trait' IDENT [generics_def] [ '&' '[' sep(lifetime_param, ',') ']' ] [ ':' bound ('+' bound)* ] [where_clause] '{' (trait_item terminator*)* '}'
method_sig_or_default = [modifier] IDENT [generics_def] '(' [self_param ','] params ')' [type] [where_clause] [ body ]     // no body = required method, a body = default method
trait_item = method_sig_or_default | assoc_const | 'type' IDENT [ ':' bound ('+' bound)* ]      // associated type; no default (`AssocTypeDefault`, 5.18)
           | impl_def                                                                      // a provided impl of another trait, see below
                                                                                          // used as `This.Output` inside the trait and its impls
```

```
ok   trait Fault: Display + Debug { kind(&this) Kind }
ok   pub trait Ordered: Eq + PartialOrd {}                // trait inheritance, empty body
ok   trait Iterator { type Item; next(&mut this) ?This.Item }
ok   trait Convert<T> where T: AutoClone { into(this) T }
```

**Provided impls.** An `impl` inside a trait gives every type that implements the trait that other trait as well, as a default method gives it a method:

```
ok   pub trait OverflowingAdd<R = This>: MaxValue + MinValue {
         overflowingAdd(this, right R) Overflowing<This>          // the one method a type writes

         impl CheckedAdd<R> checkedAdd(this, right R) ?This => this.overflowingAdd(right).ok()
         impl WrappingAdd<R> wrappingAdd(this, right R) This => this.overflowingAdd(right).Overflow{it}.Underflow{it}
         impl SaturatingAdd<R> saturatingAdd(this, right R) This => this.overflowingAdd(right).Overflow{This.MAX}.Underflow{This.MIN}
     }

ok   u8::{
         impl OverflowingAdd overflowingAdd(this, right u8) Overflowing<u8> {      // also gives `CheckedAdd` and `SaturatingAdd`
             sum := u16.(this) + u16.(right)                                       // always fits
             if sum > u16.(u8.MAX) { Overflowing.Overflow(u8.lossy(sum)) } else { Overflowing.Ok(u8.lossy(sum)) }
         }
         impl WrappingAdd wrappingAdd(this, right u8) u8 => u8.lossy(u16.(this) + u16.(right))      // its own, without the test: wins
     }

ok   a := 200u8
     a.overflowingAdd(100)       // Overflow(44)
     a.checkedAdd(100)           // None
     a.wrappingAdd(100)          // 44
     a.saturatingAdd(100)        // 255
```

- **It is a supertrait too.** Every type with the outer trait has the provided one, so `T: OverflowingAdd` also gives `T: CheckedAdd`, without listing it after the `:`. Traits that need each other this way or as supertraits are `TraitCycle`.
- **The type's own impl wins.** Where the type has a named impl of the provided trait, that one is used (the order is in 5.26). Two traits that both provide one trait to a type are
  `OverlappingImpl`, until the type has a named impl of it.
- **It counts as written at the impl of the outer trait.** `X::impl OverflowingAdd` must be allowed to write `X::impl CheckedAdd` by the orphan rule (`OrphanMethod`, 2.3), and what the provided trait requires is checked for `X` there.
  A fault in it names both traits. A provided impl through a blanket impl of the outer trait is a blanket impl itself.
- **A whole impl only.** It gives everything the other trait requires (`MissingTraitMethod`, `MissingTraitItem`), and may call what the outer trait has. What a type must still write is a method of the outer trait.

### 2.10 type declaration [core]

```
type_decl = [vis] 'type' IDENT [generics_def] [ view_def ] ':=' [ 'distinct' [vis] ] type [ 'limit' limit_range ]    // the `vis` after `distinct`: who may make one from its base
limit_range = [ lit_or_const ] ( '..' | '..=' ) [ lit_or_const ]    // literals and constants only, as in range patterns (5.6)
```

Without `distinct` it is a plain alias (same type, interchangeable). With `distinct` it is its own type (no implicit conversion; use a cast).

**In: the cast from the base.** `T.(base)` makes a value of a `distinct` type and moves the base value into it: `Meters.(2.5)`, `StringBuilder.([dyn]u8.())`. It is built in and runs no code.

- **Who may write it** is said before the base type, as for a struct field: nothing is the declaring package, `pub(crate)` the crate, `pub` everyone; elsewhere it is `PrivateItem`.
  So a type with an invariant is safe as declared: only `std.str` can write `str.(bytes)`. Code outside goes through what the type offers (a `pub` cast from another type, `tryFrom`, a named function).
- **It cannot be replaced.** A written cast from the base type itself (`Meters::This.(v f64)`) is `DuplicateItem`: a constructor that checks has a name or is `tryFrom`. Casts from other types are written as usual (2.4) and end in `This.(base)`.
- **No default.** `T.()` exists only when the type writes it (`This.() => This.(..)`), because the default of the base may break the invariant.
- **On a shared reference** the cast is `unsafe` and needs the same visibility: `unsafe { <&str>.(bytes) }` turns a `&[..]u8` into a `&str` with no copy. The author promises that what is behind it satisfies the type's invariant;
  others call a safe function that checks (`str.fromUtf8`). There is none from `&mut base`. Outside `unsafe` it is `UnsafeCast`.
- A `distinct` type in a body has no visibility there (4.5): all code that can name it may write the cast. The C types (5.21) have their own casts, and a limited type only `tryFrom` (below).

**Out: the cast to the base.** A `distinct` type has the cast to its base type by default: `f64.(meters)`, `[]u8.(text)` (this moves the value, as any by-value conversion). On **shared references** the same cast is free and
keeps the layout: `<&[..]u8>.(&text)` (2.4) turns a `&str` into a `&[..]u8` with no copy. The cast on a **`&mut`** view (`&mut str..` to `&mut [..]u8`) needs `unsafe` (`UnsafeCast` without it), because writing through it can break the invariant of the distinct type
(valid UTF-8 for `str`). `#[noBaseCast]` on the declaration turns the base cast off (value and reference) **outside the declaring package**, for a type that wants to hide its representation; its own methods still read it.

```
ok   type Id := uint
ok   pub type Meters := distinct pub f64              // `Meters.(2.5)` from anywhere
ok   pub type Email := distinct str                    // `Email.(text)` only in this package
ok   Email::{ pub tryFrom(text str) ?This => if text.contains('@') { Some(This.(text)) } else { None } }
ok   Text::{ pub This.() => This.([dyn]u8.()) }        // `type Text := distinct [dyn]u8`: its default
ok   #[noBaseCast] pub type Handle := distinct u64      // `u64.(handle)` is `PrivateItem` in another package: the representation is hidden
ok   type MolRes<T = none> := Res<T, MolFault>            // package-level, the default
ok   type Text& := &str                               // an alias of a type that borrows is a view (3.1)
err  email := Email.("x".copy)         // PrivateItem, in another package
err  Meters::This.(v f64) => ..       // DuplicateItem: the cast from the base is built in
err  type Id := pub uint              // VisibilityNotAllowed: a plain alias has no cast of its own
err  type A := B                      // TypeCycle, with `type B := A`
err  type Id uint                    // needs `:=`
err  type := uint                    // missing name
```

**Limited types.** `type Name := T limit range` declares a new type whose values are the values of `T` inside `range`. `limit` exists **only here**, at the end of a type declaration: it is not a type expression,
so `x u8 limit 1..=9` or `?u8 limit 1..` are not types, and the parser meets `limit` in exactly two places (here and after a `for` head, 5.5).

```
type NonZeroU8 := u8 limit 1..                 // 1..=255
type Percent   := u8 limit 0..=100
type Other     := u8 limit 0..=100             // the same type as `Percent`
type Lower     := char limit 'a'..='z'
type Level     := distinct u8 limit 1..=5      // its own type
```

- **Structural, like a range.** `u8 limit 0..=100` is one type wherever it is declared, conceptually the prelude type `Limit<u8, 0..=100>`; the bounds are normalised to an inclusive range, so `u8 limit 1..`
  and `u8 limit 1..=255` are the same. A plain `type` declaration is an alias of it (`Percent` and `Other` above mix freely), and `distinct` makes a nominal type as usual (2.10), with the base cast to the limited type.
  The `Limit<..>` form is not written in source: a const generic argument stays an INT (3), and the declaration is the one spelling.
- **Base and bounds.** `T` is an integer type or `char`, or an alias of one (`LimitNeedsInteger` otherwise, so no floats: `NaN` is in no range). The bounds are literals or constants of `T`; a missing bound is the end of `T`.
  An empty range is `EmptyLimit`, a bound outside `T` is `LiteralOutOfRange`.
- **In: only `tryFrom`.** `Percent.tryFrom(x) ?Percent` is the one way to make a value, for constants too (it is a `const` function: `const FULL Percent := Percent.tryFrom(100).Some{it}.else{ constPanic("FULL") }`).
  There is no cast into a limited type and no literal conversion: `p Percent := 50` is a type mismatch. This holds for a `distinct` one too, so its base takes no visibility (`distinct pub u8 limit 1..=5` is `VisibilityNotAllowed`).
- **Out: the base cast.** `u8.(p)` is free, as for `distinct` types, and `#[noBaseCast]` turns it off outside the declaring package.
- **Operations.** No arithmetic or bit operators (`LimitOperator`): compute on the base and come back with `tryFrom`. A limited type has `==`, `<` and the other comparisons with itself, and `Clone`, `Debug`, `Hash`, `Eq`, `Ord`, `Serialize` and `Deserialize` from the prelude, as its base type has
  (it serializes as the base value; deserializing checks the range). It is a prelude type, so nobody writes these impls on it; a `distinct` limited type is a type of its own and follows 5.14 (`Level::impl(Serialize, Deserialize) {}`).
  Also, `match` on it uses base-value patterns whose exhaustiveness counts only the values in the range.
- **Layout and niches.** The layout of `T`; the values outside the range are niches, so `?NonZeroU8` is one byte and an enum can keep its tag in the unused values.
  Making a limited value from raw bits (`transmute`, `Ptr`) outside the range is undefined behavior (5.31).

```
ok   q := Percent.tryFrom(input)?                       // `?` on the `?Percent`
ok   n := u8.(q) + 1                                    // arithmetic on the base
ok   match q { 0 => "none", 1..=99 => "some", 100 => "all" }     // exhaustive: only 0..=100 counts
ok   small ?NonZeroU8 := None                           // one byte
err  p Percent := 50                                    // type mismatch: use `Percent.tryFrom(50)`
err  p := Percent.(input)                               // no cast into a limited type
err  r := q + 1                                         // LimitOperator
err  x u8 limit 1..=9 := 5                              // `limit` only ends a type declaration
err  type Half := f64 limit 0.0..=0.5                   // LimitNeedsInteger
err  type Bad := u8 limit 9..=1                         // EmptyLimit
```

### 2.11 member types [later]

A struct, enum or type declaration may stand in the block attached to a struct or enum. It is a **member** of that type, like its functions and variants, and is named through it.

```
ok   struct MyMap(values []This.Entry)::{
         struct Entry(key str, value int)
         first(&this) &This.Entry => &this.values[0]
     }
ok   e := MyMap.Entry(key: "a", value: 1)
ok   struct Map<K, V>(entries [dyn]This.Entry)::{
         pub struct Entry(key K, value V)::{ borrowKey(&this) &K => &this.key }      // the owner's `K` and `V`
     }
ok   show(e &Map<str, int>.Entry) { .. }
ok   Map<K, V>.Entry::impl Report { .. }           // methods and impls elsewhere: the owner declares the generics
err  first(e &Entry) { .. }                        // UnknownName: write `MyMap.Entry`
err  MyMap::{ struct Entry(key str) }              // MisplacedMemberType: only in the block of the declaration
err  Map<K, V>::{ enum State (A, B) }              // MisplacedMemberType
err  struct Bag<T>(n int)::{ struct Slot<U>(a U) } // GenericMemberType
err  enum Shape (Circle)::{ struct Circle(r int) } // DuplicateItem: a variant has this name
```

- **Always through the owner:** `This.Entry` in the owner (its fields and variants included), `MyMap.Entry` elsewhere, never a bare `Entry`, so a member type hides nothing. It is not imported by itself: import the owner.
- **Only in the attached block** of the declaration, so that all member types of a type are seen where it is declared. **One level:** a member type may have methods and impls, not member types.
- **Visibility** is that of a method: the package, or `pub(crate)` / `pub`.
- **One namespace.** A member type with the name of another member (a variant, an associated constant, an associated type that an impl gives to the owner) is `DuplicateItem`.
- **The owner's type parameters** are visible in it, with the bounds of the declaration, and are always part of it: `Map<str, int>.Entry` and `Map<str, bool>.Entry` are two types, also when `Entry` uses only `K`. It has no type parameters of its own (`GenericMemberType`): a type that needs them is declared next to the owner.
- **Lifetimes are not inherited.** A member type that borrows is a view type with its own `&` (3.1).
- **`This`** in a member struct or enum is the member itself; on the right of a member `type` it is the owner: `type Entries := [dyn]This.Entry`.

---

## 3. Types

```
type        = primitive
            | 'type'                                   // a compile-time-only value that is a type (`FieldInfo.ty`, `const` parameters), 5.13
            | path [ generics_use ] [ '..' ]           // named type, `Ast.File`, `Std.Fs.Path`, `This`, `This.Output`, `List<int>`; a trailing `..` names the unsized pointee (3.3): `str..`
            | path generics_use '.' IDENT [ view_use ]   // a member type of a generic type: `Map<str, int>.Entry` (2.11)
            | path [ generics_use ] view_use           // a type that borrows (3.1): `Lexer&`, `Iter<int>&`, `Lexer&'a`, `Pair&['a, 'b]`; a suffix `&` exists only in type position
            | '?' type                                 // option: `?T` is sugar for `Option<T>`, binds tighter than `&`: `?&T`
            | 'impl' bound ('+' bound)*                // opaque type, only in parameter and return position: `impl Iterator<Item = I>`
            | 'extern' STRING 'Fn' '(' sep(type, ',') ')' [ type ]   // C function pointer type: `extern "C" Fn(i32) i32` (5.21)
            | 'dyn' bound ('+' bound)*                 // trait object: `&dyn Display`, `Arc<dyn Shape + Send>`; `dyn` directly after `[` and before `]` is the dynamic array instead
            | '&' [LIFETIME] type | '&' [LIFETIME] 'mut' type   // references, optional lifetime (3.1)
            | '*' type                                 // pointer [later]
            | '(' sep(type, ',') ')'                   // tuple type
            | '(' sep(IDENT type, ',') ')'             // named tuple type
            | fn_trait                                 // function type / bound (3.2)
            | array_type
path        = [ path_root '.' ] IDENT ('.' IDENT)*     // package prefix and associated types; resolved later, the parser takes all of it
path_root   = 'crate' [ '.' 'this' ] | 'extern'          // `crate.shapes.Vec2`, `crate.this.helper`, `extern.serde.Serialize` (5.43)
array_type  = '[' expr ']' type                        // fixed:   [3]int, `[SIZE * 2]u8`: any constant expression of type `uint` (an INT, a constant, a const parameter)
            | '[' '_' ']' type                         // fixed, length inferred from the literal
            | '[' ']' type                             // owned fixed-length heap slice: []int, Rust's Box<[int]>
            | '[' '..' ']' type                        // unsized slice, no owner: [..]int, Rust's [int]; only behind a pointer (3.3)
            | '[' '&' [LIFETIME] ']' type             // ref slice
            | '[' '&' [LIFETIME] 'mut' ']' type       // mutable ref slice
            | '[' 'dyn' ']' type                       // dynamic array
generics_def = '<' sep(generic_param, ',') '>'         // definition side: types and consts; lifetimes are never here (3.1, `LifetimeInGenerics`)
generic_param = 'const' IDENT type                     // const generic: `<const N uint>`, used as a value and in `[N]T`
              | IDENT [ ':' bound ('+' bound)* ] [ '=' type ]     // `T = none` is a default type argument
                                                       // bound = type (trait) | LIFETIME | 'This' '.' '(' [type] ')'   (`T: 'static`)
                                                       // `T: This.()` = T has a default constructor, `T: This.(U)` = T casts from U
where_clause = 'where' sep((IDENT | 'This' | LIFETIME) ':' bound ('+' bound)*, ',')   // bound may also be a LIFETIME: `T: 'a`, `'b: 'a`; `This` may be bounded: `where This: Sized`
                                                       // a bound may be `'?' 'Sized'`, the one maybe-bound (5.18)
view_def     = '&' [ '[' sep(lifetime_param, ',') ']' ]     // declaration: `&` = one hidden lifetime `'This`, `&['a, 'b: 'a]` = named lifetimes (3.1)
lifetime_param = LIFETIME [ ':' LIFETIME ('+' LIFETIME)* ]  // `'a`, `'b: 'a` ('b outlives 'a)
view_use     = '&' [ LIFETIME | '[' sep(LIFETIME, ',') ']' ]  // use: `Pair&` (elided), `Lexer&'a` (exactly one), `Pair&['a, 'b]` (all, in order)
generics_use = '<' sep(type | IDENT '=' type | INT, ',') '>'    // `Item = T` binds an associated type; INT for const generics; Rust-like, no turbofish: call<int>(), List<int>
```

`none` is the unit type. There is no type spelling `()`. `never` is the type of an expression that does not finish (`return`, `break`, `continue`, a call to `panic`); a `never` value coerces to any type, and no value of type `never` exists. `Res<T, E>` and `Option<T>` are ordinary generic types of the prelude.
`impl Bound` is allowed in parameter type position (`open(p impl Into<Path>)`, anonymous generic) and as a return type; elsewhere it is a fault.

```
ok   x ?int := Some(1)
ok   y ?&T := this.list.get(i)
ok   f(p impl Into<Path>) impl Iterator<Item = int>
ok   shapes [dyn]Arc<dyn Shape>          // `[dyn]` is the array, `dyn Shape` the trait object
ok   draw(s &dyn Shape)
ok   sink &mut dyn Writer + Send
ok   Ast.File
ok   buf [N]u8                    // N is a const generic
```

```
ok   x int := 1
ok   p &mut int := &mut x
ok   t (int, str) := (1, "a")
ok   n (id int, name str) := (id: 1, name: "a")
ok   a [_]int := [1, 2, 3]
ok   d [dyn]int := [dyn]int.[1, 2, 3]
ok   s [&]int := &[1, 2, 3]
ok   List<int>
ok   Map<str, List<int>>
err  x [3 := 1                   // unclosed
```

Type arguments in a type position and in a call share the same `generics_use` rule.
The closing `>>` of nested generics is **split by the parser** into two `>` (the lexer keeps `>>` as a shift token).

### 3.1 lifetimes [core for syntax, semantics later]

sol is borrow checked. A lifetime is `'name`, as in Rust, but it is never a generic parameter: a **type** lists its lifetimes after `&`,
a **function** introduces one by using it.

```
&'a T            &'a mut T            [&'a]T            [&'a mut]T
Lexer&           Lexer&'a             Iter<T>&          Iter<T>&'a              // a type with one lifetime: a view type (below)
Pair&            Pair&['a, 'b]        Pair&['_, 'b]                             // a type with several, named in brackets
```

Most code never names a lifetime: elision (below) covers functions, and **view types** (end of this section) cover types that hold references.
Named lifetimes are for the rest: results that borrow from only some inputs, and types with more than one lifetime.

- **Declaration.** Lifetimes are never written in `<..>` (`LifetimeInGenerics`, the fault shows the sol spelling).
  - A **type** (struct, enum, type alias) declares them after its name and generics: `&` for one hidden lifetime (a view type, below) or `&['a, 'b: 'a]`
    to name them (rule 6 below). A **trait** names its lifetimes: `trait Visitor&['de]`.
  - A **function or method** declares none: a named lifetime is introduced by its first use in the signature (parameters, return type, generic bounds,
    `where`): `longest(a &'a str, b &'a str) &'a str`. A lifetime that appears only inside `Fn(..)` bounds is quantified for that bound instead (5.41).
  - A **method-block or impl head** may name the lifetimes of its type, `Pair&['a, 'b]::{ .. }` (as `Entry<T>::` names its type parameters), and may introduce
    new ones, `Config::impl Visitor&'de { .. }`. In a method, a name the head declared (or `'This`) is the head's; any other is the method's own.
  - Inside a body nothing is introduced: a lifetime written there comes from the signature or the head (`UndeclaredLifetime` otherwise).
- **Use.** A reference names one with `&'a T`. A type that borrows is written with its `&`: `Pair&` elides every lifetime, `Lexer&'a` names the one lifetime of a
  type that has exactly one, `Pair&['a, 'b]` names all of them in declaration order (`'_` for one to infer). A wrong count is `LifetimeCount`; `Name&['a]` formats as `Name&'a`.
- **`'static`.** The whole program. It needs no declaration: `&'static str`, `T: 'static`. The type of a string literal is `&'static str`.
  Wherever a value is a compile-time constant, an elided lifetime is `'static`: in a `const` or global (`const NAME &str := "a"` means `const NAME &'static str := "a"`)
  and in an enum's `as` type (`enum Symbol as &str (..)`, 2.7).
- **`'_`.** The anonymous (elided) lifetime. It may appear in a type (`Pair&['_, 'b]`, `&'_ int`) and means "infer it". It is never declared.
- **Bounds.** `'b: 'a` means `'b` outlives `'a`; `T: 'a` means every reference inside `T` outlives `'a`. `T: 'a` works in a generic bound and in `where`;
  `'b: 'a` in a type's `&[..]` and in `where`: `pick(a &'a int, b &'b int) &'a int where 'b: 'a`.
- **Elision in function signatures** (a reference without a lifetime), same three rules as Rust:
  1. every elided lifetime in the parameters becomes its own fresh lifetime;
  2. if there is exactly one input lifetime (elided or not), it is assigned to every elided lifetime in the return type;
  3. if one of the parameters is `&this` or `&mut this`, the lifetime of `this` is assigned to every elided lifetime in the return type;
  4. otherwise, with **several** input lifetimes, every elided lifetime in the return type borrows from **all** of them: it is a fresh lifetime that every input lifetime outlives,
     so the result lives as long as the shortest input. `longest(a &str, b &str) &str` needs no annotation. It is always sound; when the result really borrows from only one
     input, name the lifetimes to say so (callers then get the looser constraint): `first(a &'a str, b &str) &'a str`.
  An elided lifetime in the return type with **no** input lifetime at all is a fault (`MissingLifetime`): `name() &str` (write `&'static str`).
  A view type (below) counts as one input or output lifetime, exactly like a reference.
- **Types that hold references** are **view types** (below): `struct View&(data [&]u8)`. Named lifetimes, `struct Pair&['a, 'b](..)`, are for
  types that need more than one. `struct View(data [&]u8)` is `MissingLifetime` with the hint to add `&`.
- **Unused parameters.** An unused lifetime in a type's `&[..]` is `UnusedLifetime`; an unused **type** parameter is allowed (`struct StructVisitor<T>(name &'static str)` only names `T` in an impl's associated type), so no `PhantomData` is needed.
- **Uniqueness.** A type's `&[..]` names each lifetime once, and every named lifetime must be declared or introduced (`UndeclaredLifetime`),
  except `'static` and `'_`, which are never declared.
- **No unbounded lifetimes.** A lifetime that appears only in the return type (Rust's `fn f<'a>() -> &'a T`) never exists: by the next rule it is `SingleUseLifetime`, and the elided form is
  `MissingLifetime`. This holds for `unsafe` functions too; safe code writes `&'static T`, which shortens to any `'a` at the use, and unsafe code that makes a reference from
  a pointer names what it borrows from (an anchor, 5.31).
- **Associated types.** `type Item := &T` in an impl is `MissingLifetime`: an associated type is one type for the whole impl, not one per call, so it names a lifetime of the type, `type Item := &'a T`.
- **Single use.** A lifetime that a signature introduces and uses only once means the same as an elided one, and is usually a typo (`&'b` for `&'a`):
  `SingleUseLifetime`, write the reference without it. A head's lifetimes and `'This` are exempt.
- The parser only checks syntax and declaration; the borrow checker (later) owns the semantics.

```
ok   first(list [&]int) &int => list[0]                           // elision rule 2
ok   get(&this, index I) ?&T => this.list.get(index)             // elision rule 3
ok   longest(a &'a str, b &'a str) &'a str => a                  // `'a` is introduced by its first use
ok   longest(a &str, b &str) &str => a                            // elision rule 4: the same as the line above
ok   first(a &'a str, b &str) &'a str => a                       // precise: the result borrows only from `a`
ok   pick(a &'a int, b &'b int) &'a int where 'b: 'a => b
ok   name() &'static str => "sol"
ok   wrap<T: 'static>(v T) T => v
ok   struct Pair&['a, 'b](a &'a int, b &'b int)                 // two named lifetimes
ok   struct View&['a](data [&'a]u8, mutData [&'a mut]u8)        // one, named; the view type `struct View&(data [&]u8, mutData [&mut]u8)` says the same
ok   x &'a mut int := &mut y                                     // in a body whose signature introduced `'a`
ok   p Pair& := ..                                               // both lifetimes elided
ok   'a'                          // a char, not a lifetime
err  name() &str => "sol"                              // MissingLifetime: no input to borrow from, write `&'static str`
err  longest(a &'a str, b &'a str) &'b str => a       // SingleUseLifetime: `'b` appears once (a typo for `'a`, or write `&str`)
err  struct View(data &'a int)                         // UndeclaredLifetime: a type declares its lifetimes, `struct View&(data &int)`
err  f<'a>(a &'a int) &'a int => a                     // LifetimeInGenerics: write `f(a &'a int) &'a int`
err  struct Pair<'a, 'b>(a &'a int, b &'b int)         // LifetimeInGenerics: write `struct Pair&['a, 'b](..)`
err  x Pair&'a := ..                                   // LifetimeCount: `Pair` has two lifetimes, write `Pair&['a, 'a]` or `Pair&`
err  struct Pair&['static, 'b](..)                     // `'static` cannot be declared
```

**View types.** A struct or enum that holds references is marked **once** with `&` after its name (and generics), and is written with `&` wherever it is used as a type, like a
reference. It has **one hidden lifetime**, so the common case, a type that borrows from one source (a lexer, a parser, an iterator, a slice into a buffer), never names a lifetime.

```
struct Lexer&(src &str, pos uint)                   // every elided reference inside uses the view's one lifetime
enum Token&(Ident(&str), Num(int))
struct Iter<T>&(items [&]T, i uint)                 // generic: the `&` follows the generics, in the declaration and in every use

Lexer::{                                            // the method block names the type without `&`
    make(src &str) This& => This(src:, pos: 0)                  // elision rule 2: the view borrows from `src`
    word(&mut this) &'This str => ..                            // `'This` = the view's lifetime: the word outlives the `&mut this` borrow
    rest(&this) &str => ..                                      // elision rule 3: borrows from `this`
}
Lexer::impl Iterator { type Item := Token&'This; next(&mut this) ?Token&'This => .. }      // `Item` borrows from the source, not from `&mut this`

lex(src &str) Lexer& => Lexer.make(src)            // the borrow is visible in the signature; `Lexer.make` uses the name, no `&`
x Iter<int>&'a := ..                                 // naming the lifetime: `Lexer&'a`, `Iter<int>&'a`
```

1. **Declaring.** `struct Name&(..)`, `struct Name<T>&(..)`, `enum Name&(..)`. Every reference in the fields or payloads without a written lifetime, and every field of a view type
   written `Other&`, uses the view's lifetime. The one lifetime stays hidden; a type that needs more names them all (rule 6). `'static` may still be written.
2. **Using.** In type position a view type is always written with its `&`: `Lexer&` (elided, the elision rules of this section apply to it exactly as to a reference) or `Lexer&'a`
   (a type with several lifetimes: `Pair&`, `Pair&['a, 'b]`).
   `Lexer` without `&` in a type is `MissingViewMarker`; `&` on a type that is not a view is `NotAView`.
   **Types carry the `&`, names do not.** Wherever a **type** is written, also inside an expression, the `&` is there: annotations, parameters, return types, fields,
   generic arguments (`Map<str, Lexer&>.make()`) and cast targets (`[dyn]Spanned&.()`, `[dyn]Token&.[..]`, `Token&.(x)`, `<&Token&>.(x)`). Where the view's **name** is used
   as a namespace, there is no `&`: static calls (`Lexer.make(src)`), struct literals (`Lexer(src:, pos: 0)`), variant paths (`Token.Ident(name)`, `.Ident(name)`), patterns,
   method-block and impl heads (`Lexer::{ .. }`; a head may name the lifetimes with `&[..]`, which declares them for the block). A name written with a bare `&`
   (`Lexer&.make()`) is `ViewMarkerOnName`. So a type has one spelling everywhere.
3. **`'This`.** Inside the method blocks and `impl`s of a view type, `'This` is its lifetime and `This` is the view with that lifetime (Rust's `Self` = `Lexer<'a>`); `This&` is
   the view with an elided lifetime. `'This` is needed only to return or name data that outlives the `&this` borrow (a slice of the source, the `Item` of an iterator).
   Elsewhere `'This` is `UndeclaredLifetime`.
4. **Generics.** When a type argument holds references itself (`Iter<&str>&`, `Iter<Lexer&>&`), the compiler infers that it outlives the view (`T: 'This`); nothing is written.
   A generic container is never a view type: `[dyn]&str` or `Map<str, Lexer&>` borrow only through their type arguments. A type is a view only if its **own** fields hold references.
5. **`&mut`.** A view may hold mutable references (`struct Writer&(out &mut [dyn]u8, written uint)`); it then moves like any value that holds a `&mut`, lend it with `&mut w`.
   Behind a `&mut`, the pointee may not contain the view's lifetime again (`MutBorrowsView`): `struct Parser&(lexer &mut Lexer&)` would be `&'x mut Lexer<'x>`, which keeps the
   lexer borrowed for its whole life (a mutable reference is invariant in what it points to). Hold the inner view by value, `struct Parser&(lexer Lexer&)`, or name the
   lifetimes: `struct Parser&['a, 'src](lexer &'a mut Lexer&'src)`. A named lifetime that is used on both sides is the same fault: `&'a mut Pair&['a, 'b]`.
6. **Named lifetimes.** `struct Pair&['a, 'b](a &'a int, b &'b int)` declares the type's lifetimes by name, for types that need more than one (bounds as
   `&['a, 'b: 'a]`). With one named lifetime, elided references in the fields use it, as in a view; with several, an elided one is `MissingLifetime`.
   The type is used like a view (`Pair&`, `Pair&['a, 'b]`) and has no `'This`: its blocks name the lifetimes in the head, `Pair&['a, 'b]::{ .. }`, or leave them elided.
   A trait with lifetimes always names them (`trait Visitor&['de]`, used as `V: Visitor&'de`), because a trait's `This` is the implementing type.

```
ok   struct Writer&(out &mut [dyn]u8, written uint)
ok   struct Parser&(lexer Lexer&, depth uint)              // holds the lexer by value: one lifetime is enough
ok   struct Parser&['a, 'src](lexer &'a mut Lexer&'src)    // named lifetimes: a borrowed lexer
ok   tokens(src &str) [dyn]Token& => ..                     // a container of views: the elements borrow from `src`
err  struct Lexer(src &str)                                // MissingLifetime: a type that holds references is a view, write `struct Lexer&(..)`
err  lex(src &str) Lexer => ..                             // MissingViewMarker: write `Lexer&`
err  x Data& := ..                                         // NotAView: `Data` holds no references
err  struct Parser&(lexer &mut Lexer&)                     // MutBorrowsView: hold the lexer by value or name the lifetimes
err  struct Cursor<'b>&(a &int, b &'b int)                 // LifetimeInGenerics: write `struct Cursor&['a, 'b](a &'a int, b &'b int)`
err  helper(x &str) &'This str => x                        // UndeclaredLifetime: `'This` only exists in a view type's blocks
ok   out := [dyn]Spanned&.()                                // a cast target is a type: it keeps the `&`
ok   kinds [dyn]Token& := [dyn]Token&.[.Num(1)]           // one spelling of the type on both sides
err  out := [dyn]Spanned.()                                 // MissingViewMarker: the cast target is a type
err  lexer := Lexer&.make(src)                              // ViewMarkerOnName: a static call uses the name
```

### 3.2 function types and bounds [core]

```
fn_trait    = [ 'async' ] ('Fn' | 'FnMut' | 'FnOnce') '(' sep(type, ',') ')' [ type ]      // `async Fn(A) R`: an async closure or async function value (5.22) [later]
```

Same shape as a function signature: parameters in parentheses, the return type after them with **no `->`**; an omitted return type is `none`.
The return type ends before a `+`: in a bound list or after `impl`/`dyn`, `Fn() T + Send` is the two bounds `Fn() T` and `Send` on the whole function type, never a return type `T + Send`.
A return type that itself needs `+` is written as a type parameter with both bounds: `F: Fn() R, R: A + B` (`impl` stands only in a function's parameters and result, 3).
`Fn` is for closures that only read, `FnMut` mutate captured state, `FnOnce` consume it.

```
ok   apply<F: Fn(int) int>(f F, v int) int => f(v)
ok   andModify<F: FnOnce(&mut T)>(this, func F) This
ok   orInsertWith<F: FnOnce() T>(this, default F) &'This mut T     // a method of the view `Entry<T>&` (3.1)
ok   run(f Fn(int, int) bool) => ...
ok   where F: FnMut(&T) bool
err  f<F: Fn(int) -> int>()       // `->` is not part of the syntax
err  f<F: Fn>()                   // missing parameter list
ok   start(f impl Fn() T + Send)    // `+ Send` bounds the closure, not `T`
```

### 3.3 slice types [core]

There is one unsized slice type, `[..]T` (length known only at runtime, no owner), and the other slice spellings are sugar over it:

| sol | Rust | meaning |
|---|---|---|
| `[..]T` | `[T]` | unsized slice, only allowed behind a pointer |
| `[]T` | `Box<[T]>` | owned, fixed length |
| `[&]T` / `[&'a]T` | `&[T]` | shared reference |
| `[&mut]T` / `[&'a mut]T` | `&mut [T]` | mutable reference |
| `[dyn]T` | `Vec<T>` | growable array |
| `[3]T`, `[_]T` | `[T; 3]` | fixed length in the type (`_` = inferred from the literal) |
| `Arc<[..]T>` | `Arc<[T]>` | shared slice, one allocation |
| `Rc<[..]T>` | `Rc<[T]>` | same, single-threaded |

`[..]T` outside a pointer, reference or smart-pointer argument (`x [..]int`, a bare field, a return type) is a fault (`UnsizedValue`).
**Owner types and their pointee (`T..`).** A type declared as `distinct []U` (or `distinct [dyn]U`) owns its elements; writing `..` after its name gives the **unsized pointee**
that references and shared pointers point at: `[]u8..` is `[..]u8`, and for `str` it is `distinct [..]u8`, which the compiler derives from the declaration (nothing extra is declared).

```
pub type str           := distinct []u8      // default string: owned, fixed length (Rust's Box<str>)
pub type StringBuilder := distinct [dyn]u8   // growable, only for building text
```

The bases have no `pub`, so only `std.str` makes either one from bytes (2.10); `StringBuilder.()` is an empty one and `str.(builder)` the same as `builder.build()`.

| sol | Rust |
|---|---|
| `str` | `Box<str>` (the default string) |
| `str..` | `str` (unsized text; only behind a pointer) |
| `&str` (= `&str..`) | `&str` |
| `&mut str` | `&mut Box<str>`: a reference to the owned `str` (O188) |
| `&mut str..` | `&mut str` |
| `Arc<str..>` | `Arc<str>` |
| `Rc<str..>` | `Rc<str>` |
| `StringBuilder` | `String` |
| `builder.build()` returns `str` | `String::into_boxed_str` |

`str..` follows the same rule as `[..]T`: outside a pointer, reference or smart-pointer argument it is a fault (`UnsizedValue`). A string literal has the type `&'static str..`.
**`T..` reads as *the contents of a `T`*:** what a view points at. For an owner it is the unsized pointee above; for any other type it is the type itself (`int..` is `int`), so generic code may write `&K..` for "a view of a `K`" (O188).

**References to owners (O188).** A **fixed-length owner** is `[]E` or a `distinct` type over one (`str`, `CStr`, `Path`, `type Name := distinct str`):

| written | means |
|---|---|
| `&str`, `&[]T`, `&Name` (the concrete type) | **the view**, the same type as `&str..`, `[&]T`, `&Name..`: a pointer and a length; a literal is one |
| `&mut str`, `&mut []T` | **a reference to the owner**, one pointer: writing through it replaces the whole value (`*name = "x".copy`) |
| `&mut str..`, `[&mut]T` | **the mutable view**: it changes the elements in place and cannot replace the value (`ViewNotOwner`) |
| `&T`, `&mut T` in generic code, with `T` an owner | a reference to the owner: a `&T` always points at a `T` |
| `&[dyn]T`, `&StringBuilder` | a reference to the owner (growable owners, below) |

- **Shared references are views** for a fixed-length owner, because a view loses nothing there (the box's length is the view's) and `&` cannot write. So `greet(name &str)` takes `"a"` and `&owned` alike, and `&str` stays the common parameter type.
- **`&mut` refers to the owner**, because only the owner can be given a new value. A literal is never `&mut`, so a reference to an owner always has a box behind it.
- **Generic code** sees references to the owner for `&T` and `&mut T` alike: with `T = str`, `replace(&mut text, ..)`, `swap`, `IndexMut` of a `[dyn]str` (`list[0] = "w".copy`) and `*slot = value` replace the whole string, and `Ptr.from(&x)` points at a `T`. Such a reference coerces to the view (5.15); a view never becomes one, so a literal cannot fill a generic `&T` with `T = str` (`T` would be the unsized `str..`: `BoundNotMet` on `Sized`, unless `T: ?Sized`).
- **The expression** `&text` on an owner is the view, unless a generic `&T` is expected, where it is the reference to the owner; `&mut text` is the reference to the owner, and coerces to `&str` or `&mut str..` where one of those is expected.
- **Growable owners** (`[dyn]E`, `StringBuilder`, a `distinct` type over one) are referred to as themselves by `&` too, because a shared reference carries the capacity (`capacity(&this)`); they coerce to their view (5.15), as in Rust.
- **Impls serve the contents.** In an impl on a fixed-length owner `&this` is the view, so the impl is also one for `O..`: the methods of a trait that take `&this` (`Hash`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`, `Debug`, `Display`) are the same bodies for `O..`, and methods that take `this` or return `This` are left out, as by the implied `where This: Sized` (5.18). So `Map.get(key &K..)` hashes a `&str` the way the stored `str` was hashed, also for a `Name` with a hand-written `Hash`. For a growable owner `O..` has the impls of `[..]E`, and an impl written on the owner has to agree with them; nothing checks it (Rust's `Borrow` works so).

**Owned and borrowed text never convert implicitly.** The expression `&text` on an owned `str` (or any `O` declared `distinct []U`) is the shorthand reference, so it **is** a `&str` and borrows the contents:
`Keyword.tryFrom(&text)` needs nothing more. Going the other way is always spelled out, with one of two forms:

- `.copy` on a `&str` (a literal or a view) makes an owned `str`: `"end of input".copy`. The same rule gives `[]T` from a `&[..]T` (`view.copy`), so `.copy` on any reference to an unsized owner pointee allocates the owner.
- `f"..."` is always an owned `str`, with or without placeholders: `f"end of input"`.

So a `match` that produces a `str` writes `.Newline => "end of line".copy` next to `.Num(n) => f"number {n}"`; there is no `.toString()` (the text of a `Display` value is `.displayStr()`, PRELUDE) and no literal that silently allocates.
`as &str` enums (2.7) and `&str` constants (both `'static`) avoid the allocation entirely.

```
ok   greet(name &str) { }       greet("a")        greet(&owned)           // a literal and `&owned` are both `&str`
ok   owned str := "a".copy
ok   owned2 str := f"a"
err  owned3 str := "a"          // `&'static str..` is not `str`: write `"a".copy` or `f"a"`
err  greet(owned)               // `str` is not `&str`: write `&owned`
ok   reset(name &mut str) { *name = "x".copy }          // a reference to the owned `str`: the caller's string is replaced
err  reset2(name &mut str..) { *name = "x".copy }       // ViewNotOwner: a view changes the bytes, it cannot replace the string
ok   replace(&mut text, "z".copy)                       // generic `&mut T`, `T = str`: the whole string of `text`
ok   list[0] = "w".copy                                 // `IndexMut` of a `[dyn]str` refers to the owned element
ok   names.get("a")                                     // `Map<str, V>.get(key &K..)`: a view of a key, a literal fits
```

```
ok   shared Arc<[..]u8> := Arc<[..]u8>.[1, 2, 3]
ok   view [&]u8 := &buf                    // same as &[..]u8
ok   owned []u8 := []u8.[1, 2]           // owned fixed-length slice, built by the array cast
err  x [..]int := ...                     // unsized value
```

---

## 4. Statements

```
block       = '{' stmt_list '}'
stmt_list   = (stmt terminator | ';')* [ tail ]          // a `;` only ends a statement: a leading `;` or a lone `;;` is a fault (1.2)
stmt        = declare | assign | body_item | expr | return | 'break' [LIFETIME] [expr] | 'continue' [LIFETIME]      // labels: 5.17
body_item   = [attribute*] ( import | function | struct | enum | type_decl | method_block | trait_impl )      // without `vis`, see 4.5
tail        = expr                           // last expression, no terminator: the block's value
```

### 4.1 declare [core]

Every declaration uses `:=`. A type may be written before it. `mut` and `const` precede the name.

```
declare     = [ 'const' ] pattern [type] ':=' expr      // `mut` belongs to the pattern's binding: `mut x := 1`
pattern     = see 5.6      // declare and `for` take the same pattern grammar; the pattern must be irrefutable (a refutable one is a checker fault).
                           // There are no deferred declarations: every declaration has a value (`unsafe { zeroed<T>() }`, 5.12, is the escape hatch).
                           // Unwrapping an option or another enum goes through the variant-access methods (5.8): `x := opt.Some{it}.else{ return }`.
```

**Shadowing: inner blocks only.** A declaration (declare, pattern binding, parameter, closure parameter, `for` binding, `is` binding, the implicit `it`) **may** reuse the name of a
local of an **enclosing** block: a parameter, a local, a binding of an enclosing closure, variant block or `if`/`for`/`match`. Inside the inner block the new name hides the outer
one; after the block the outer one is visible again. Every nested block counts: `if`, `for`, `match` arms, plain blocks, closures, variant blocks (5.8), `const` blocks. **Head bindings** (function and closure parameters,
`for` bindings, `is` bindings of an `if`, arm patterns) belong to a scope around the body, so the body may hide them: `for line in lines { line := line.trim() }`.
Two things stay faults (`ShadowedName`):

- **Redeclaring in the same scope**: `x := 1` then `x := x + 1` in one block (there is no Rust-style rebinding; use `mut x` or a new name).
- **Hiding an item**: a local may not reuse the name of a visible function or constant of the package, an import (from a glob only its functions and constants), or a prelude type (`str`), so `ty := ty(parser)?` is an error:
  rename the local (`parsed := ty(parser)?`).

`_` is exempt. Names in sibling scopes may repeat (`for i in a {..}  for i in b {..}`), and a field or method name never clashes with a local. Nested `it` follows the same rule:
`it` is the innermost block's or closure's, and naming one with `=>` reaches the outer value.

- **Unused bindings.** A local, parameter or pattern binding that is never read is the warning `UnusedBinding`. A name that **starts with `_`** is exempt and is an ordinary variable: `_cleanup := onExit(Fn{=> flush()})` lives until the end of the scope, unlike the bare `_`, which does not bind and drops its value at once (5.16). Fields, functions and items are not checked.

```
ok   var := true
ok   var2 int := 1
ok   mut var3 := 'f'
ok   mut var4 char := 'f'
ok   const var5 := 1
ok   const var6 u8 := 1
ok   _ := compute()
ok   (a, mut b) := (1, 2)
ok   (id:, name: n) := (id: 1, name: "a")     // named tuple destructure: `id:` binds `id`
ok   Run(result:, faults:, ..) := run(src)    // struct destructure
ok   x := opt.Some{it}.else{ return }          // "let-else" is the matchMethod chain of 5.8
ok   Wrapper(inner:) := wrapped                // struct destructure (there are no tuple structs)
ok   if opt is Some(opt) { use(opt) }          // the binding hides the outer `opt` inside the branch
ok   for line in lines { line := line.trim(); .. }   // the body is inside the binding's scope: it may hide `line`
ok   parse(src &str) { src := src.trim(); .. }        // the same for parameters
ok   x := 1; if ready { x := "one"; show(x) }  // an inner block hides `x`; after the block `x` is the int again
err  x := 1; x := 2                            // ShadowedName: same scope
err  ty := ty(parser)?                         // ShadowedName: `ty` is a function of the package
err  Wrapper(inner) := wrapped                 // PositionalStructPattern (checker, O146): struct fields are always named, write `Wrapper(inner:) := wrapped`
err  a int = 1                   // a declare must use :=
err  a := 1 2                    // trailing tokens
err  mut d u8                    // no deferred declarations
err  a :=                        // missing value
```

### 4.2 assign [core]

```
assign      = place assign_op expr
place       = postfix expression whose last step is `.IDENT`, `.INT`, `[expr]` or a prefix `*`; the base may be any expression (calls included)
            // `krate.packages.forceGetMut(id).id = id`, `*slot() = 1`, `pair.0 = 1`. Whether it is really assignable is for the checker.
assign_op   = '=' | '+=' | '-=' | '*=' | '/=' | '%=' | '&=' | '|=' | '^=' | '<<=' | '>>='
```

**AST shape (decided, O54).** An assignment node is `Assign{target, op, value}` with `op` an `AssignOp` enum (`Set`, `Add`, `Sub`, `Mul`, `Div`, `Rem`, `BitAnd`, `BitOr`, `BitXor`, `Shl`, `Shr`); the compound form is never desugared to `a = a + b` in the parser,
so the place is evaluated once and tools can print the code as written. `a += b` calls the operator trait of the primitive or type (`AddAssign`-style: `impl AddAssign { addAssign(&mut this, rhs This) }`), falling back to `Add` when only that exists.

```
ok   foo = 2
ok   foo += 1
ok   obj.count -= 1
ok   *ptr = 3
ok   list[0] = 1
ok   pair.0 = 1
ok   *call() = x
ok   get(id).field = x
err  1 = 2                       // not a place
```

Compound assignment is kept as written in the AST (no desugaring in the parser).

**Order.** `place = value` and `place op= value` evaluate the value first, then the place (once), then write: `*bump(&mut y) += y` reads `y` before `bump` runs.
**`mut`.** Assigning to a place that is not `mut`, taking `&mut` of it, or calling a `&mut this` method on it is `AssignToImmutable`.

### 4.3 return and tail expressions [core]

```
return      = 'return' [expr]
```

- The last statement of a block that is an expression **without a trailing `;`** is the block's value (an implicit return).
- A trailing `;` turns it into a statement with value `none`.
- `;` is otherwise only a same-line separator (1.2).
- **No `return` at the end.** A `return` that is the last statement of the body of a function, method or closure is the warning `RedundantReturn`, whose safe fix (7.1) leaves the
  keyword out. A `return` inside an `if`, a loop or a `match` is never one, and neither is `return .Variant(..)`: a line cannot start with `.` (1.2), so there the `return` is needed.

```
ok   add(a int, b int) int { a + b }          // tail
ok   add(a int, b int) int { return a + b }   // RedundantReturn (warning): write `a + b`
ok   finish() Res<none, Fault> {
         flush()
         return .Ok                      // no warning: `.Ok` alone would continue the line before
     }
ok   log(a int) { print(a); }                 // value is none
ok   f() { a := 1; b := 2 }                   // two statements on one line
err  f() int { a := 1;; }                     // `;;`
```

### 4.4 expression statement [core]

Any expression, including a call: `add(1, 2)`.

### 4.5 items in a body [core for functions, later for the rest]

A function, struct, enum, type declaration (also `distinct`) or import may appear anywhere a statement may, in the body of a function, method or closure.

- **Scope.** The name is visible in the whole block it stands in, also above its declaration and in the bodies of the other items of that block, and nowhere else.
  An import in a body binds its names there and not in the rest of the file; a trait it names is in scope there (5.26).
- **No visibility.** `pub` and `pub(crate)` are **invalid** on an item or local in a body (`VisibilityNotAllowed`); the parser reports it and still parses the rest. The fields and methods of a local type take none either: all code that can name the type sees them.
- **Nothing of the function around it** is visible in a function or type in a body: no locals or parameters (`LocalFromOuterFunction`; use a closure), no type parameters (`UnknownName`; declare its own) and not the outer `This`. An import is only names, so this does not concern it.
- **Shadowing** is that of 4.1: an item in a body may not have the name of an item of the package, an import of the file or a prelude name, nor of a local or item in the same scope (`ShadowedName`). It may hide one of an enclosing block.
- **Methods and impls** may stand in a body only for a type **declared in the same block** (`NonLocalImpl`), attached to its declaration or as `Count::{ .. }` and `Count::impl ..`. An impl for any other type would change the whole program from inside one function.
  The short form `Count::add(..) { .. }` is for file level: in a body `Count::name(` is always the Rust spelling of a call (`RustSpelling`, 7.1), and before a body its hint is `Count::{ add(..) { .. } }`.
- **Not in a body:** `trait` and `extern` blocks (`TopLevelKeywordInBody`).
- A value of a local type may leave the body, though its name does not: through `impl Trait` or a trait object.

```
ok   outer() int {
         inner(x int) int => x * 2
         inner(21)
     }
ok   summary(lines [&]str) int {
         import std.collections.Map
         struct Count(words int = 0, chars int = 0)::{
             add(&mut this, line &str) { this.chars += line.len() }
         }
         type Counts := [dyn]Count
         Count::impl AutoClone {}
         ..
     }
err  outer() { pub inner() {} }                    // VisibilityNotAllowed
err  outer<T>(x T) { struct Pair(a T, b T) }       // UnknownName: write `struct Pair<U>(a U, b U)`
err  outer() { int::impl Report { .. } }           // NonLocalImpl
err  outer() { struct Point(x int) }               // ShadowedName, when the package has a `Point`
err  outer() { trait Local {} }                    // TopLevelKeywordInBody
```

---

## 5. Expressions

Almost everything is an expression (`if`, `for`, `match`, blocks). Binding powers, low to high:

| level | operators | assoc |
|------:|-----------|-------|
| 0 | `..` `..=` (range; both operands optional) | none |
| 1 | `\|\|` | left |
| 2 | `&&` | left |
| 3 | `==` `!=` `<` `<=` `>` `>=` `is` (the right side is a pattern, 5.6) | none (non-chainable) |
| 4 | `\|` | left |
| 5 | `^` | left |
| 6 | `&` | left |
| 7 | `<<` `>>` | left |
| 8 | `+` `-` | left |
| 9 | `*` `/` `%` | left |
| 10 | `**` | right |
| prefix | `-` `!` `&` `&mut` `*` (deref) | |
| postfix | call `(..)`, index `[..]`, field/method `.name`, `.copy`, `.type`, `->name`, `?` | |

Assignment is a statement, not an expression (4.2). The exact table must match `BinaryOperatorKind`'s
precedences in the AST crate; there is exactly one definition of it (see section 8).

```
expr        = binary
binary      = unary (binop unary)*                       // Pratt, table above
unary       = ('-' | '!' | '&' | '&' 'mut' | '*') unary | postfix      // in prefix position the token `**` is split into `*` `*` and `&&` into `&` `&` (as `>>` is split in generics, O145)
postfix     = primary ( call | index | '.' IDENT [call] | '.' INT | '.' 'copy' | '.' 'type' | '.' IDENT block | '.' 'else' block | '->' IDENT block | '?' )*      // `.Some{..}`: a variant block (5.8)      // `t.0`, `t.0.1`
index       = '[' expr ']'                              // expr may be a range, see 5.9
attribute   = '#' '[' IDENT [ '(' sep(expr, ',') ')' ] ']'      // see 5.11 for the places it may appear
primary     = literal | IDENT | path_root '.' IDENT | 'this' | '_' | '(' expr ')' | '(' ')' | block | closure     // `crate.a.add(1, 2)` without an import (5.43)
            | '.' IDENT [call]                          // variant with an inferred type: `.Some(1)`, `.None`, `.Rect(w: 1, h: 2)`
            | 'unsafe' block                            // unsafe block, see 5.12
            | if | for | match | array_lit | tuple_lit | named_tuple_lit | struct_lit | cast_use
```

### 5.1 literals [core]

```
literal     = INT | FLOAT | CHAR | STRING | BYTES | 'true' | 'false' | FSTRING | FARGS [later]
```

`()` is the none **value**; there is no none type spelling `()`.

**Format specs.** Inside an f-string `{expr:spec}` the spec is `[[fill]align][sign]['#']['0'][width]['.' precision][type]`, like Rust: `align` is `<` `^` `>`, `sign` is `+`, `width` and `precision` are digits or a nested `{expr}` (`{x:>{w}.{p}}`),
and `type` is empty (`Display`), `?` (`Debug`), `#?` (pretty `Debug`), `x` `X` `o` `b` (`LowerHex` `UpperHex` `Octal` `Binary`), or `e` `E` (`LowerExp` `UpperExp`). A spec the type does not support is `UnsupportedFormat`.
`Display` has the method `fmt(&this, f &mut Formatter&) Res<none, FmtError>` and `Debug` has `debug` with the same signature: both traits are always in scope, so one name would make every `x.fmt(f)` an `AmbiguousMethod`.
`&T` and `&mut T` have the `Display` and the `Debug` of `T`, and no other trait of it. `fstr".."` is a `FmtArgs&`, a type of `std.fmt` that is `Display`: a local, a parameter or a field may hold it, for as long as what it borrows lives.
The `Debug` of text is a literal that sol reads back (5.24): a `str` between `"`, a `char` between `'`. Escaped are `\`, that quote, `\n`, `\r`, `\t`, `\0`, and as `\u{..}` the other control characters and the bidirectional ones of the lint `BidiControl` (1.3). Everything else is written as it is, `é` and emoji too.
A type of your own that implements `Sink` is written into through `mut f := Formatter.(&mut sink)` and `x.fmt(&mut f)?`, or with the provided method `sink.writeFmt(fstr"{x}")?`.
It writes one method, `write(&mut this, text &str)`. `writeChar(&mut this, ch char)` is provided: it calls `write` with the character as UTF-8 text and allocates nothing; a sink may write its own for speed, with the same bytes as result.
`FmtError` only means "stop"; the sink that `f` writes into keeps its own error. The parsed spec reaches the trait as `f.spec()`, a `FormatSpec(fill char, align Align, sign bool, alternate bool, zeroPad bool, width ?uint, precision ?uint)`; `f.pad(text &str)` and `f.padNumber(text &str)` apply width, fill, align and precision for implementors.

**Variants with a `none` payload.** A variant whose payload type is `none` is written without the payload, in construction and in patterns: `Ok` is `Ok(())`, `.Done` is `.Done(())`, and the pattern `Ok` matches `Ok(_)`.
`Res<none, E>` therefore reads `Ok` / `Err(e)`. The long form `Ok(())` stays legal (it is the general rule with the value `()`), like `f(name:)` next to `f(name: name)`. The parser needs nothing new (`IDENT [ call ]` already allows no call);
the checker rejects a bare variant whose payload is not `none` (`MissingPayload`) and a payload given to a variant that has none (`UnexpectedPayload`). A bare `Ok` is the variant, never a function value.

**The short form is preferred.** Where sol has a shorthand, the long form is the warning `LongForm`, with a safe fix (7.1):

| long | short |
|---|---|
| `f(name: name)`, also in a struct literal and a pattern (5.2) | `f(name:)` |
| `Ok(())`, `.Done(())`: a `none` payload that is written out | `Ok`, `.Done` |
| `f() T => { .. }`: a function whose expression is a plain block | `f() T { .. }` |

The block of a match arm (`.A => { .. }`) has no shorter form and is not one. `LongForm` and `RedundantReturn` (4.3) are a matter of style and stay warnings at every strictness level (12.3).

### 5.2 calls [core]

```
call        = [generics_use] '(' sep(arg, ',') ')'
arg         = [attribute*] ( expr | IDENT ':' expr | IDENT ':' )    // positional, named, or named shorthand; attributes only on named arguments (5.11)
```

Named arguments follow all positional ones. A **trailing colon** is the shorthand for an argument whose value is a variable of the same name: `f(name:)` means `f(name: name)`.
The parser decides on tokens alone: `IDENT` `:` followed by `,` or `)` is the shorthand, followed by anything else it is a full named argument. It is valid wherever named arguments are: calls, struct literals,
named tuples and struct-like variants (5.7, 5.8), and in their patterns (5.6); it mixes freely with the full form.

```
ok   add(1, 2)
ok   add(a: 1, b: 2)
ok   add(1, b: 2)
ok   add(a:, b:)                 // same as add(a: a, b: b)
ok   add(1, b:)                  // named shorthand after a positional argument
err  add(:a)                     // the colon goes after the name
ok   add(
         1,
         2,
     )
ok   parse<int>("1")
ok   pick<?T>(x)                 // `?T` and paths are type-like too
ok   pair<int, str>(1, "a")
ok   a < b                       // comparison, never generics
ok   a < b && c > d              // comparison: no `(` after the `>`
err  add(1, a: 2, 3)             // positional after named
err  add(1 2)                    // missing comma
```

**Generic-vs-comparison rule** (no backtracking, no parsing during the scan): after an `IDENT` in expression position,
`<` starts type arguments **iff** all of these hold:

1. **Tight open:** the `<` directly touches the identifier (no whitespace or newline between them).
2. A token-level scan finds the balanced matching `>` (a `>>` counts as two closers), and everything between contains only type-like tokens: IDENT, primitive types, LIFETIME, `,` `.` `?` `&` `mut` `*` `dyn` `_` `(` `)` `[` `]` INT and nested `<` `>`. Whitespace inside is free (`Map<str, List<int>>`).
3. **Tight close:** that `>` directly touches the next token, and that token is `(` (call or struct literal) or `.` (static member, e.g. `List<int>.make()`).

Otherwise `<` is the comparison operator. "Touches" is the adjacency of 1.0 (`prev.end == next.start`); it needs no lexer support beyond token spans.
Generic arguments must therefore be written tight; comparisons are written with spaces.

**`SpacedGenericArgs`.** A spacing slip never becomes a different valid program, because comparisons are non-chainable: `f <int>(1)`
fails as a chained comparison. When it fails, the parser checks whether the tokens would pass rules 2 and 3 with the spaces around
`<` / `>` removed; if so it reports `SpacedGenericArgs` ("generic arguments are written tight: `f<int>(1)`") with the fix, instead of
the comparison fault. The check reuses the scan of rule 2, so it costs nothing on valid code.

The rule is only for expression position. In a type position there is no comparison, so spacing is free (`x Map< str, int > := ...` parses).

Comparisons are non-chainable, so `a < b > (c)` was never a valid comparison and costs nothing.
The only remaining ambiguity is the unspaced, comma-separated form `f(a<b, c>(d))`: it reads as a generic call. Write `f((a<b), c>(d))` or add spaces.
The lexer keeps `>>` as a shift token; the parser splits it when closing nested generics (the second `>` then touches the next token as usual).

```
ok   f<int>(1)                    // generic call
ok   pair<int, str>(1, "a")       // generic call, spaces inside are fine
ok   List<int>.make()             // static member on a generic type
ok   Point<int>(x: 1, y: 2)       // struct literal
ok   Map<str, List<int>>.make()   // nested, `>>` split by the parser
ok   f(a < b, c > (d))            // two comparisons: spaces around `<` and `>`
ok   a < b                        // comparison
ok   a < b && c > d               // comparison
err  f <int>(1)                   // SpacedGenericArgs: `<` does not touch `f` (read as `f < int > (1)`), write `f<int>(1)`
err  f<int> (1)                   // SpacedGenericArgs: `>` does not touch `(`, write `f<int>(1)`
err  f<int>                       // no `(` or `.` after `>`: comparison, then missing operand
```

### 5.3 method calls [core]

```
object.name(args)        // instance
Type.name(args)          // static call
```

`Type::name` is only used in method **definitions** (2.3).

```
ok   list.push(1)
ok   u8.max()
ok   a.b.c()
ok   obj
         .first()
         .second()
```

### 5.4 if / else [core]

```
if          = 'if' cond block [ 'else' ( if | block ) ]
cond        = expr            // variant access blocks not allowed here unless parenthesised
```

`if` is an expression: `x := if a { 1 } else { 2 }`. Without `else` the value is `none`, so the block may not end in another value (`MismatchedTypes`): a `;` drops it (4.3), `if done { this.bump(); }`.
The same holds for a `match` and an `if` with `else` whose own value is not used: the arms still give one type (`MismatchedTypes`), and an arm drops a value with `;` or `_ := expr` (O179):
`match x { .A => { v.insert(k, 1); }, .B => v.push(2), }`, or `.A => { _ := v.insert(k, 1) }`.
The condition is a `bool` (`MismatchedTypes`); nothing else is true or false.

In a `cond` (`if`, `for`, `match`) a `{` never continues the expression: `.IDENT {` / `->IDENT {` is not a variant access block (5.8);
the `{` is always the block of the `if`/`for`/`match`. So `if this.done { return }` reads the field `done`. A variant access in a condition is written in parentheses.
Struct literals need nothing: they use parentheses (5.7), so `if p == Point(x: 0, y: 0) { .. }` just works.

```
ok   if true { a := 1 } else if false { b := 2 } else { c := 3 }
ok   x := if a > b { a } else { b }
ok   if this.done { return }                       // field `done`, then the block
ok   for this.running { step() }
ok   if p == Point(x: 0, y: 0) { reset() }       // a struct literal is not braces, nothing to disambiguate
ok   if (opt.Some{it > 0}.else{ false }) { go() }  // variant access in a condition needs parentheses
err  if opt.Some{it > 0}.else{ false } { go() }    // `{it > 0}` is the block of the `if`, then `.else` has nothing to continue
err  if done { this.bump() }      // MismatchedTypes when `bump` returns a value: write `this.bump();`
err  if { }                       // missing condition
err  if true a := 1               // missing block
```

### 5.5 for [core]

```
for         = [ LIFETIME ':' ] 'for' [ for_head ] ( 'limit' expr block 'else' block | block )   // `'outer: for ..`, label rules in 5.17
for_head    = expr                                    // while
            | pattern 'in' expr                       // foreach
            | pattern ',' pattern 'in' expr           // foreach with index
```

A `for` with no head is the endless loop (Rust's `loop`); with an expression it runs while the expression is true; with `in` it runs over an iterator.
The body may end in a value, which is dropped: `for .. { this.bump() }` needs no `;` (unlike an `if`, a loop body never is the value of the loop).

**Limited loops.** `for <head> limit N { body } else { overrun }` runs the body at most `N` times; the `else` block says what happens when the loop wanted more.
- **`else` is required.** A `limit` without `else` is `LimitWithoutElse`, so every limited loop states its overrun. An `else` without `limit` is `ElseWithoutLimit`:
  sol has no Python `for .. else` (which means "no `break`"), and the fault says so.
- **`N`** is any expression of type `uint`, evaluated **once**, before the first round; changing what it was computed from inside the body does not move the limit.
  A round counts when it starts, so `continue` counts. A constant `limit 0` is the warning `ZeroLimit` (the body can never run).
- **Look-ahead.** After `N` rounds the loop checks its head once more: `for cond` evaluates `cond`, `for x in it` calls `it.next()`, the headless loop always has
  another round. Only if there would be one does `else` run; a loop that needs exactly `N` rounds ends normally and never reaches `else`.
  With `limit 0` the check happens before the first round, so `else` runs exactly when the loop has anything to do.
- **`it` in `else`.** For `for x in it` (and `for i, x in it`) the item that the look-ahead fetched, the one that got no round, is bound as `it` in the `else` block, as in a
  variant block (5.8); it is dropped at the end of the block like any local. `for cond` and the headless loop bind nothing.
- **`else` is outside the loop.** `break` and `continue` in it act on the enclosing loop (`BreakOutsideLoop` when there is none). `continue` there is the warning
  `ContinueInLimitElse`, because it reads as if it continued the limited loop.
- **Values.** Only the headless loop gives a value: `break value` leaves it with that value, and with a limit the `else` block gives a value of the same type
  (`never` fits anywhere). A headless loop without a value-`break` has the type `never` (or that of its `else`). A loop with a head can end normally, which gives no
  value, so it is a statement and `break value` in it is `BreakValueWithHead`.

```
ok   for { a := 1 }
ok   for running { b += 1 }
ok   for el in array { a := el }
ok   for i, el in array { index := i }
ok   for mut el in array { el += 1 }
ok   for _ in array { n += 1 }
ok   for x limit 100 { } else { panic("x stayed true") }          // limit is after the head (`for { .. }` is always the headless loop, 5.4)
ok   for line in lines() limit 10_000 { handle(line) } else { return Err(.TooLong(next: it)) }   // `it`: the line that got no round
ok   for queue.isNotEmpty() limit 1_000 { step(&mut queue) } else { log("gave up") }
ok   port := for limit 10 { p := randomPort(); if p.isFree() { break p } } else { 8080 }        // a value from the headless loop
ok   for x in xs limit 0 { } else { return Err(.NotEmpty) }        // `else` runs if `xs` has anything (and `ZeroLimit` warns)
ok   for row in rows { for cell in row limit 64 { use(cell) } else { continue } }   // `continue` acts on `for row` (warning `ContinueInLimitElse`)
err  for x in xs limit 100 { }                // LimitWithoutElse
err  for x in xs { } else { }                 // ElseWithoutLimit: not Python's for-else; use `limit N`
err  found := for x in xs limit 9 { if x > 0 { break x } } else { 0 }   // BreakValueWithHead: only the headless loop gives a value
err  for el in { }                // missing iterable
```

### 5.6 match and patterns [later]

```
match       = [ 'const' ] 'match' cond '{' [ arm_item ( ',' arm_item )* [ ',' ] ] '}'        // `cond` as in 5.4; `const match` 5.13
arm_item    = arm | 'const' 'for' for_head '{' arm ( ',' arm )* [ ',' ] '}'     // a compile-time `for` generating one arm per iteration (5.13)
                                                                       // every arm but the last is followed by `,`, also after a block body (`MissingArmComma`);
                                                                       // a newline never separates arms (a line starting with `.` would continue the previous arm, 1.2)
arm         = [attribute*] pattern [ 'if' expr ] '=>' arm_body
arm_body    = block | expr | assign | return | 'break' [LIFETIME] [expr] | 'continue' [LIFETIME]   // an assignment or a jump is allowed as an arm body
```

One pattern grammar serves `match`, `is`, `declare` (4.1), `for` heads (5.5), closure parameters (5.10) and function parameters of destructuring kind.
Declare, `for` and closure positions need an **irrefutable** pattern (the checker decides; the parser accepts the full grammar).

```
pattern     = [ '|' ] pat ( '|' pat )*                                // or-pattern
pat         = [ IDENT '@' ] base_pat                                  // `n @ 1..=9` binds n and tests the range
base_pat    = '_'                                                     // discard
            | [ 'mut' ] LOWER_IDENT                                   // binding: starts with a lowercase letter or `_` (O15)
            | UPPER_IDENT [ field_pats ]                              // prelude or imported variant, unit struct or constant: `None`, `Some(x)`, `MAX`
            | literal | '-' (INT | FLOAT)                             // literal test
            | lit_or_const '..' lit_or_const | lit_or_const '..=' lit_or_const    // range test: `0..=9`, `'a'..='z'`
            | '&' [ 'mut' ] pat                                       // reference
            | '(' sep(pat, ',') ')'                                   // tuple pattern: 2+ items or one item with a trailing comma
            | '(' pattern ')'                                         // grouping, so an or-pattern can sit inside `@`: `n @ (1 | 2)`
            | '(' ')'                                                 // the none value `()` (5.1)
            | '[' sep(slot_pat, ',') ']'                              // slice or array pattern (5.23): `[]`, `[a, b]`, `[first, ..rest]`, `[.., last]`
            | '(' sep(IDENT ':' [ pat ], ',') [ ',' '..' ] ')'        // named tuple pattern: `(id:, name: n)`; it starts with `IDENT ':'`
            | [ path ] '.' IDENT [ field_pats ]                       // variant: `.None`, `.Some(x)`, `Shape.Rect(w:, h: 0)`, `.Field(..)`
            | path [ generics_use ] field_pats                        // struct: `Run(result:, faults:, ..)`, every field named
field_pats  = '(' ( '..' | sep(field_pat, ',') [ ',' '..' ] ) ')'       // `..` may stand alone: "any payload"
field_pat   = pattern | IDENT ':' [ pattern ]                         // positional (tuple-like variants), or by field name (structs, struct-like variants); `name:` alone binds `name`;
                                                                      // an or-pattern is allowed: `.Symbol(.A | .B)`
slot_pat    = pattern | '..' [ LOWER_IDENT ]                         // `..` skips any number of elements, `..rest` binds them as a slice (at most one per pattern)
lit_or_const = literal | '-' (INT | FLOAT) | path        // a path here ends in an UPPER_IDENT constant
```

- Bindings and names are told apart **lexically**, by the naming rule O15: an identifier that starts with a lowercase letter (or `_`) in a pattern is a binding;
  one that starts with an uppercase letter is a variant, unit struct or constant (`None`, `Some(x)`, `MAX`). So patterns need no name resolution.
- `|` inside a pattern is the or-pattern, never bitwise or, so `x is .A | .B` tests two variants. Every alternative binds the same names, with the same types and the same `mut`: `.A(x) | .B` and `mut x | x` are `OrPatternMismatch`.
- Named fields (structs, struct-like variants, named tuples) are matched by name, as they are built (5.7, 5.8): `.Rect(w:, h:)` binds both fields, `.Rect(w: 0, ..)` tests one,
  `Run(result:, ..)` takes a struct apart. Positional sub-patterns are only for tuples and tuple-like variants (`PositionalNamedField` otherwise).
- `x is not pattern` is the negated test (`is` followed by the keyword-like word `not`, level 3 too); it binds no names, so its pattern may only use `_`, literals and variants without bindings
  (a binding in it is `BindingInNegatedPattern`). Use it for the early-exit guard: `if this.peek() is not .Symbol(.LParen) { return .. }`. `not` is only special directly after `is`; elsewhere it is an ordinary name.
- `x is pattern` is a boolean expression (precedence level 3, non-chainable). In an `if` / `&&` chain the names it binds are visible in the then-branch.
  It replaces Rust's `matches!` and `if let`.
- `if let` and `let ... else` do not exist: use `if x is Some(v) { .. }` for a test and the variant chain to unwrap, `v := x.None{ return }` or `v := x.Some{it}.else{ return }` (5.8). There is deliberately one form that unwraps a value.

```
ok   match shape {
         .Empty => 0,
         .Circle(r) => r * r * 3,
         .Rect(w:, h:) if w == h => w * w,
         .Rect(w:, h:) => w * h,
     }
ok   match n { 0 => "zero", 1 | 2 => "few", x @ 3..=9 => "some", _ => "many" }
ok   match pair { (0, y) => y, (x, 0) => x, (x, y) => x + y }
ok   match result { .Ok(v) => total = v, .Err(e) => return Err(e) }       // assignment as arm body
ok   if token is .Ident(_) | .Keyword(_) { }
ok   if opt is Some(v) { v }
ok   ready := a is Some(_) && b is None
ok   if token is not .Ident(_) { return }
err  if token is not .Ident(name) { }          // BindingInNegatedPattern
ok   match never { }                // an empty match parses; whether it is allowed is for the checker
ok   match shape { .Empty => { 0 }, .Circle(r) => { r }, Shape.Rect(w:, ..) => { w } }
err  match shape { .Empty => { 0 }
                   .Circle(r) => { r } }   // `.Circle` would continue the block of the first arm: write the `,`
ok   match tok { .Symbol(.Plus | .Minus) => 1, .Field(..) => 2, n @ (A | B) => 3, () => 4, _ => 0 }
err  match x { .A => 1 .B => 2 }    // arms need a `,` between them (a newline is not enough: a line starting with `.` would continue the previous arm)
```

**Binding modes (matching through references).** The rules are Rust's default binding modes, with no `ref` / `ref mut` keywords. They hold for `match`, `is`, `declare`, `for` heads, closure and function parameters and
the payload of a variant-access block (5.8).

1. **By value.** Matching a value of type `T` (not a reference) binds each name **by value**: the field is copied (`AutoClone`) or moved out of the scrutinee. Moving out of something borrowed (a field behind `&`,
   a `*r` place, an index) is `MoveOutOfBorrow`; match on a reference instead.
2. **Through a reference.** When the scrutinee has type `&T` or `&mut T` and the pattern is not a `&` pattern, the match sees through the reference and the mode becomes **reference**: every name binds a
   `&Field` (or `&mut Field` behind `&mut`), and the mode stays in effect for the whole sub-pattern. So `match stmt { .Let(name:, value:) => .. }` with `stmt &Stmt` gives `name &str` and `value &Expr`
   (an owned `str` field is seen as `&str`, 3.3).
3. **An explicit `&` pattern** consumes one reference layer and resets the mode to by-value: `&Some(n)` on `&?int` binds `n int` (the field must be `AutoClone`). `&mut` patterns do the same for `&mut`.
4. **`mut` bindings** are by value only: `mut x` in reference mode is `MutBindingInRefMode` (take a copy instead: `x.copy`).
5. **Forcing a mode.** To bind by reference from a value you own, match on `&value` or `&mut value`; to take values out of a reference, write `&`-patterns or `.copy` the result. A `match` never moves its scrutinee
   unless some binding moves out of it.
6. **Where it applies.** `x is pattern` follows the same rules (the names it binds are references when `x` is). `for e in &list`, `for (a, b) in &pairs` bind references per element. In a variant-access block
   (5.8) `it` is the payload by value for a value receiver and `&Payload` / `&mut Payload` for a reference receiver. A closure parameter pattern follows the type of the argument it receives.
7. **Reading through a reference.** Field access, method calls and indexing see through references and boxes automatically (`stmt.name`, `value.show()`, `this.chars[i]`). Operators on primitives (`a + b`,
   comparisons) also accept `&` operands of `AutoClone` primitives. Nothing else converts: passing a `&f64` where an `f64` is expected needs `*r` (`AutoClone` types only) or `r.copy`.
8. **`.copy`.** `place.copy` makes an **owned value** from a place or a reference: a bit copy for an `AutoClone` type, `Clone` otherwise, and on a reference to an unsized owner pointee (`&str`, `[&]T`) it
   allocates the owner (`str`, `[]T`, 3.3). There is no `.clone()`; `.copy` is the one spelling.

```
ok   match stmt { .Let(name:, ..) => name.copy, _ => "".copy }   // stmt &Stmt: name is &str, `.copy` makes the owned str
ok   match opt { Some(n) => n, None => 0 }                  // opt ?int by value: n is int
ok   match &opt { Some(n) => *n, None => 0 }                // reference mode: n is &int
ok   match opt_ref { &Some(n) => n, &None => 0 }            // opt_ref &?int: `&` pattern, n is int
ok   if tok is .Ident(name) { name.copy }                   // tok &Token: name is &str
ok   for (index, value) in &pairs { total += *value }       // value is &int
err  match opt_ref { Some(mut n) => n }                     // MutBindingInRefMode
err  match opt_ref { Some(n) => n + "a" }                   // n is &int
err  match this.items { [first, ..] => first }              // MoveOutOfBorrow when `this` is `&this`: match `&this.items`
```

### 5.7 constructors and literals

```
array_lit       = '[' sep(expr, ',') ']'                   // [core]
                | '[' type ':' sep(expr, ',') ']'          // element cast   [later]
                | cast_type '.' '[' ( sep(expr, ',') | 'for' [ [ pattern ',' ] pattern 'in' ] expr [ '=>' expr ] ) ']'     // array cast, also of a generator: `List.[for x in xs => x * 2]`     [later]
                | '[' 'for' [ pattern ',' ] pattern 'in' expr '=>' expr ']'   // generator with a head   [later]
                | '[' 'for' expr ']'                                        // iteration shorthand: `[for iter]` is `[for el in iter => el]`   [later]
tuple_lit       = '(' expr ',' [ sep(expr, ',') ] ')'                // two or more items, or one item and a trailing comma: `(a,)`
named_tuple_lit = '(' IDENT ':' [expr] ( ',' IDENT ':' [expr] )* [ ',' ] ')'   // every field is named; `name:` is `name: name`
struct_lit      = path [generics_use] call          [later]      // a call whose callee is a struct: named arguments only, a last `..` / `..expr` fills the rest
```

```
ok   [1, 2, 3]
ok   (1, 2)
ok   (1,)                        // one-element tuple
ok   (1)                         // not a tuple: parenthesised expression
ok   (id: 1, name: "a")          // named tuple
ok   (id:, name:)                // named tuple from the variables `id` and `name`
ok   Data(text:, value: 2, ..)   // `..` fills the other fields from their declared defaults
ok   Data(text:, ..other)        // `..expr` takes the other fields from `other`
ok   Data(..)                    // every field from its declared default
ok   This(
         span:,
         #[if(debug)]
         backtrace: v.backtrace,
     )
ok   ptr *int := new(1)                            // the prelude function `new(v T) *T`, not a keyword
ok   arr []int := []int.[1, 2, 3]
ok   arr [dyn]int := [dyn]int.[1, 2, 3]
ok   []u8.[for _ in 3 => 0]                       // three zeros: an integer iterable counts
ok   List.[for i in runtimeNumber => i]            // i counts 0..runtimeNumber
ok   List.[for el in list => f(el)]                // one element per item
ok   [dyn]&str.[for line.split(",")]              // shorthand: the items as they are
ok   [for 4]                                       // `0, 1, 2, 3` when the type says `[]int`
ok   List.[for i, el in list => (i, el)]           // index and element
err  (1 2)                        // missing comma
err  (id: 1, 2)                   // an unnamed field in a named tuple
err  Data("a", 2)                 // a struct takes named arguments only (StructPositionalArg)
```

**Generators.** `[for head => body]` builds an array whose elements are `body`. The head has the same shape as a `for` loop (5.5): `for el in iterable`, `for i, el in iterable`, with `_` when the item is not used (`for _ in 3 => 0`).
An **integer** where an iterable is expected means `0..n`, so `for i in n` counts and `[for _ in 3 => 0]` is three zeros. The body is evaluated once per item, in order, and the generator does not
know its length at compile time unless the iterable does. As a value it is an `IntoIterator<T>` whose `sizeHint` is exact when the iterable has a `Len` (a list, a range, an integer) and open when it has not (an iterator); either way it goes to the one array cast (2.4).
**Iteration shorthand.** `[for iter]` (no `=>`) is `[for el in iter => el]`: the array of the items of `iter`, unchanged. `[dyn]&str.[for line.split(",")]` is a `[dyn]&str` of the pieces, `[for 4]` is `0, 1, 2, 3` (an integer is a range), and `[for xs.iter().filter(Fn{it > 0})]` collects what an iterator produces.
It is the same generator, so it follows the same typing rules (below) and goes to the same array cast (2.4). The parser tells the two shapes apart after `for`: a head followed by `in` or `,` has a pattern, an expression followed by `]` is the shorthand (an expression followed by `=>` is `MissingForPattern`: write `for _ in n =>`).

**A generator needs a type.** A bare `[for ..]` takes its type from the expected type (a declaration `xs []int := [for i in n => i]`, a parameter, a return type); without one it is `UntypedGenerator`
(write `Type.[for ..]`).

**Array literals and slices.** A literal `[a, b, c]` has the type `[N]T` and is an owned value. A `[&]T` parameter takes `&[a, b, c]`: the one conversion is the explicit `&` (then the reborrow coercion of 5.15 turns `&[N]T` into `[&]T`); a value never becomes a slice (O45). An empty `[]` takes its element type from the expected type (`minMax(&[])` when the parameter is `[&]int`), and without an expected type it is `UntypedEmptyArray`.

**Struct literals.** A struct is built like a call: `Data(text:, value: 2)`. The callee names a struct (PascalCase, O15, so the parser needs no lookup to know it is not a function), every argument is named
(`StructPositionalArg` otherwise, also for a variant with named fields; a field left out without `..` is `MissingArgument`, also one with a default), and the last argument may be `..` (the other fields from their declared defaults) or `..expr` (from `expr`, 5.36). The parser reads all of this as an ordinary call:
`..` and `..expr` are range arguments, and the checker, which knows the callee is a struct, reads a last range argument as the update. A tuple-like variant with a range payload (`Some(..5)`) is unaffected.

**Tuples and blocks.** `(a, b)` and `(name: x)` are literals; the `.(` and `.{` spellings do not exist.

- `(` in expression position: `()` is the none value, `(e)` is grouping, `(e,)` and `(e, e..)` are tuples, and `(name: e, ..)` is a **named tuple** when the two tokens after the `(` are `IDENT` and `:` (the token `:`, not `:=`).
  A `(` after an expression is a call, or a struct literal after a struct name (1.2: a newline is a terminator before `(`, so a tuple may start a line).
- `{` in expression position is **always a block**; `{}` is an empty block. No literal is written with braces, so `if c { (a: 1) }` and `x := { a := 1; a }` need no special rule.
- A statement can also begin with `(` or `{`; see rule 6 of section 6 for telling a destructuring declare from an expression.

### 5.8 variant access [later]

```
var.Variant{expr}                 // matchMethod, can stack: var.Variant1{expr}.Variant2{expr}
var->Variant{expr}                // mapMethod (like Rust `map_err` / `map`)
var.Variant{binding => expr}      // explicit binding
var.Variant{function}             // a function applied to the payload, as in `.map(function)`
```

**A variant block mirrors a closure `Fn{..}` (5.10).** Read `.Variant{..}` as "call this with the payload", the braces holding what a `Fn{..}` would hold:

| closure (5.10) | variant block | meaning |
|---|---|---|
| `list.map(Fn{it + 1})` | `opt->Some{it + 1}` | the payload is `it` |
| `list.map(Fn{x => x + 1})` | `opt->Some{x => x + 1}` | the payload is named |
| `list.map(parse)` | `text->Some{parse}` | a function is applied to the payload |
| `make(Fn{=> 0})` | `opt.None{0}` | a `none` payload binds nothing |

So `.Err{function}` is to a variant what `.map(function)` is to an iterator: any function works, not only `panic` (`.Err{AppFault.from}`, `.Some{parse}`, `.Ok{str.}`).
`it` always refers to the innermost block or closure. The one difference from a closure: a variant block is **not** a closure, so `return`, `break` and `?` act on
the enclosing function or loop (below).

A chain of `.Variant{..}` calls is **not exhaustive**, unlike `match` (5.6). It may end in an optional **`.else{block}`** that handles every variant not named before it.
Each variant may be named once per chain (`DuplicateChainVariant`), and `.else` comes last.

**The result type** depends on the **remaining variants**: the ones the chain does not name (none when it ends in `.else`):

| remaining variants | result type | value |
|---|---|---|
| none | the common type of the blocks, as in `match` | the value of the block that ran |
| exactly one, with payload `P` | `P`: every block must give a `P` (or diverge) | the payload of the remaining variant, **unwrapped**, or the block value |
| exactly one, with a `none` payload | `()`: every block must give `()` | a statement: "do this if it matches" |
| two or more | the scrutinee's enum type `E`: every block must give an `E` | the scrutinee unchanged, or the block value |

A remaining payload with several fields unwraps to a tuple (`Pair(int, str)` gives `(int, str)`) or a named tuple (`Rect(w int, h int)` gives `(w int, h int)`).
When two or more variants remain, the blocks give the **same** enum type: `res.Err{..}` cannot turn `Res<T, E>` into `Res<T, F>`, that is the map `->Err{..}`.

**`UseMapForm`** (O180). `.Some{..}` on a `?T`, or `.Ok{..}` on a `Res`, with nothing after it that handles the rest, is nearly always a map written as a match: the block's value
does not fit what the chain gives (`()` for `None`, an `E` for `Err`). That is `UseMapForm` rather than `MismatchedTypes`, with the fix `->Some{..}` / `->Ok{..}` (or `.else{..}`).
A block that does fit is fine: `opt.Some{print(it)}`.

```
ok   n := op.None{0}                               // `Some` remains: unwraps, n int (`unwrap_or`)
ok   v := res.Err{ return .Err(it) }               // `Ok` remains: v T, an early exit (`let .. else`)
ok   v := res.Err{ log(it); return }                // handle, then leave
ok   x := opt.Some{it}.else{ return }              // nothing remains: the blocks decide, x is the payload
ok   n := res.Ok{it}.Err{0}                        // every variant named, like `match`
ok   opt.Some{print(it)}                           // `None` remains (no payload): a statement, gives `()`
ok   s := token.Ident{it.text}.Keyword{it.text}.else{ "?" }
ok   t := tok.Comment{ .Space }                    // two or more remain: t Token, comments replaced by spaces
ok   (w:, h:) := shape.Circle{ return }.Empty{ return }   // `Rect(w int, h int)` remains: a named tuple
err  n := op.None{"zero"}                          // `Some(int)` remains: the block must give an `int`
err  x := opt.Some{it}                             // UseMapForm: `None` remains (no payload), so the result is `()`; to map, `->Some{it}`; or add `.else{..}`
err  r := res.Err{ .Err(AppFault.from(it)) }       // `Ok(T)` remains: the block must give a `T`; to change the error type use `->Err{AppFault.from}`
```

**Where a chain ends.** A chain is one **run** of consecutive `.Variant{..}` blocks, with an optional `.else{..}` last; every variant in it belongs to the enum of the
value the run starts on. Anything else ends the run: a field, a method call, `?`, `->Variant{..}`, or parentheses. So the chain boundaries are visible without knowing any
types. To work on a chain's unwrapped result, end the chain first, preferably with a second statement. A variant that is not one of the enum's is `UnknownChainVariant`,
and its hint suggests the parentheses or the second statement.

```
ok   item := it.next().None{ return }               // `?Res<T, E>`: `Some` remains, `item` is a `Res<T, E>`
     first := item.Err{panic}                       // a new chain on the `Res`
ok   first := (it.next().None{ return }).Err{panic} // the parentheses end the first chain
ok   name := spanned.Err{panic}.token               // a field ends the chain
ok   n := res->Err{AppFault.from}.Ok{it}.else{0}    // `->` maps; the run after it is a new chain on the mapped `Res`
err  it.next().None{ return }.Err{panic}            // UnknownChainVariant: `Err` is not a variant of `Option`; end the chain first
err  r.Err{0}.Err{1}                                // DuplicateChainVariant: one run, `Err` named twice
```

Every block of the chain (also `.else`) is an ordinary block: `return`, `break`, `continue` and `?` inside it act on the **enclosing function or loop**, which is what makes
`.None{ return }` and `.else{ return }` an unwrap. The `.else{..}` block has no payload and no `it`. The chain is the only unwrap form; it replaces `if let ... else` / `let ... else`.

- **Adding a variant can change a chain's type.** When an enum grows from two variants to three, `x.A{..}` no longer unwraps `B`: it gives `E`. That is usually a type error
  downstream, but code that accepts any type (`print(x.A{..})`, `dbg`) changes behavior silently. Name every variant or end in `.else` where that matters.

The `{...}` after the variant name is an ordinary **block** (it may hold statements and ends in a tail expression).
In a condition (`if`, `for`, `match`) a variant access must be in parentheses (5.4): `if (res.Ok{it.ready}.else{ false }) { .. }`.

**Passing a function.** When the whole body of a variant block is one bare path that names a **function**, the function is applied to the payload, as if it were passed to `map`:
`text.Some{parse}` is `text.Some{parse(it)}`, `res->Err{AppFault.from}` is `res->Err{AppFault.from(it)}` (Rust `map_err(AppFault::from)`), and `res.Err{panic}` is `res.Err{panic(it)}`.

```
x := res.Ok{it}.Err{panic}                    // same as .Err{panic(it)}
y := res->Err{AppFault.from}                   // map the error with a function: `->Err{AppFault.from(it)}`
n := text.Some{parse}.else{0}                  // `.Some{parse(it)}`
z := opt.Some{it}.None{makeDefault}            // a `none` payload: the function is called with no arguments
w := res.Ok{str.}.Err{panic}                   // `str.` is the constructor as a function (O14): `str.(it)`
```

- **What counts.** A single path expression (`panic`, `parse`, `Type.name`, `Type.`) without a call, a block, or an operator. The checker resolves it: a function (or method path, or constructor) whose parameter count matches the payload is **applied**: one parameter for a payload, none for a `none` payload (`WrongShorthandArity` otherwise).
  A path that resolves to a **value** is just that value, as before (`.Err{fallback}`), and so is a function when the expected type of the chain is a function type (a chain that returns a callback).
- **Why it needs no new syntax.** The parser sees an ordinary block with one path in it. Only the checker treats it differently, which is why the rule is limited to this position: anywhere else a bare function name is a function value (O14).
- A generic function (`panic`, `From.from`) is instantiated from the payload type, and a function that returns `never` (`panic`, `todo`) gives the arm any type, so `.Err{panic}` fits in front of `.Ok{it}`.

**Constructing** a variant never uses braces, so it cannot be mistaken for the access block above: variants are built like calls.

```
variant_lit = [ path ] '.' IDENT [ call ]           // `Shape.Circle(1)`, `.Circle(1)` (type inferred), `.Empty`
            | IDENT [ call ]                         // prelude variants: `Some(1)`, `None`, `Ok(())`, `Err(e)`
```

A tuple-like variant takes positional arguments (`Shape.Circle(1)`), a struct-like variant (`Rect(w int, h int)`) takes **named arguments** only
(`Shape.Rect(w: 1, h: 2)`). Because a line that starts with `.` continues the previous line (1.2), an inferred `.Variant(..)` may not begin a statement:
write `return .Variant(..)`, give the type, or put it after `=>`/`:=`/`,` on the same line.

```
ok   x := Shape.Rect(w: 1, h: 2)
ok   r := Shape.Rect(w:, h: 2)         // `w:` is `w: w`
ok   y := .Circle(3)
ok   z := Some((1, 2))
ok   return .None
ok   n := res.Ok{it}.Err{panic}      // function shorthand, same as .Err{panic(it)}
err  res.Ok{it}.Err{panic, log}      // two paths are not one bare path: a block with a comma is an error
err  Shape.Rect(1, 2)             // a struct-like variant needs named arguments
```

### 5.9 index, ranges and postfix extras [core]

```
index       = '[' expr ']'
range       = [expr] '..' [expr] | [expr] '..=' expr        // lowest precedence, non-associative
```

`..=` always needs an end. `..` alone is the full range. `...` is reserved and unused.

```
ok   array[index]
ok   array[i + 1]
ok   array[start..end]
ok   array[start..=end]
ok   array[start..]
ok   array[..end]
ok   array[..]
ok   for i in 0..10 { }
ok   r := 1..=5
ok   value?                       // postfix `?`, like Rust
ok   other := value.copy          // `.copy` is a postfix keyword member
ok   this.value                   // `this` is Rust's `self`
ok   pair.0                      // tuple index
ok   pair.0.1                    // nested: the lexer's FLOAT `0.1` is split by the parser
err  array[]                      // empty index
err  1..=                         // inclusive range needs an end
err  a..b..c                      // ranges do not chain
```

### 5.10 closures [core]

A closure is `Fn` followed by a braced body. Parameters (if any) come before `=>`, **without parentheses**. Without `=>` the closure takes
exactly one parameter implicitly named `it` (Kotlin rule).

```
closure     = [ 'async' ] [ 'move' ] 'Fn' '{' [ closure_params '=>' ] closure_body '}'      // `async Fn{..}` (5.22) [later], `move Fn{..}` (5.25)
closure_params = closure_param (',' closure_param)*
closure_param  = pattern [ type ]                // pattern as in 5.6; the type is optional: `Fn{a int, b int => a + b}`
closure_body   = stmt_list                       // like a block: statements, last expression is the value
```

| form | meaning |
|------|---------|
| `Fn{it.isSome()}` | one parameter, implicit `it` |
| `Fn{x => x + 1}` | one named parameter |
| `Fn{a, b => a + b}` | several parameters |
| `Fn{(i, _) => i.index()}` | one tuple parameter, destructured |
| `Fn{_ => 0}` | one ignored parameter |
| `Fn{a int, b int => a + b}` | typed parameters |
| `Fn{=> None}` | zero parameters (the empty parameter list is written `=>`) |

- `it` exists only in a closure (or variant block, 5.8) without `=>`, and in the `else` of a limited `for .. in` loop (5.5); it always refers to the **innermost** one. A nested closure that needs the outer
  value must name it: `Fn{x => list.map(Fn{it + x})}`.
- `Fn` is a keyword only when directly followed by `{`; elsewhere `Fn`, `FnMut` and `FnOnce` are ordinary identifiers (trait names).
- There is no other closure syntax: `(a) => expr` and `|a| expr` are errors. The `=>` form for functions (2.2) is unrelated and needs a name and `(`.
- `return` inside a closure returns from the **closure**, not from the enclosing function; `break` and `continue` cannot cross a closure boundary (`BreakOutsideLoop`). (The block of a variant method or of `.else{}`, 5.8, is not a closure: there `return` leaves the enclosing function.)
- A closure may capture variables; the capture mode is inferred and `move Fn{..}` forces it (5.25). The parser sees no difference.
- A function name is also a value: `option.map(function)`, `orInsertWith(T.)` (see O14).

```
ok   list.iter().map(Fn{it * 2})
ok   list.fold(0, Fn{acc, x => acc + x})
ok   entries.iter().map(Fn{(i, _) => i.index()})
ok   make(Fn{=> 1})
ok   x := Fn{it + 1}
ok   list.map(function)
err  list.map((a) => a)           // not a closure syntax
err  Fn{a, => a}                  // dangling comma
ok   Fn{a b => a}                 // one parameter `a` of type `b`, not a missing comma
err  Fn{}                         // empty closure body
```

### 5.11 attributes [core for syntax, meaning later]

`#[name]` or `#[name(args)]`, like Rust. Attributes carry compile-time behaviour (conditional compilation, derive-like helpers, formatting); sol has **no macros**,
so what Rust did with `bitflags!`, `define_enum!` or serde derives is done with attributes and `impl Trait{}` blocks, interpreted after parsing.

An attribute (any number, each on its own line or in front of the thing on the same line) may appear before:
an item, a statement, a method or cast inside a method block, an `impl` (also the stacked form), a match arm, a struct field, an enum variant, a variant payload type, a parameter, a named argument (of a call or a struct literal) and an import group item.
The parser does not interpret attribute names or arguments (`#[test]`, `#[shouldPanic("message")]`, `#[inline]`, `#[if(debug)]`, `#[display(..)]`, `#[from]` are all just `name [ '(' args ')' ]`); the arguments are any token tree with balanced brackets.
Attribute names are always identifiers; `#[pass]` marks an enum variant that postfix `?` passes up to the caller (5.15).
**Doc comments.** `/// text` before an item, field, variant, method or parameter is the attribute `#[doc("text")]` (consecutive lines join with a newline); `//! text` at the top of a file documents the file's package, and is `#![doc("text")]`.
The text is Markdown. A fenced block tagged `sol` is a **doc test**: it is compiled as the body of a `#[test]` function in the package it documents and run with the other tests; the tags `sol,noRun` (compile only), `sol,ignore` and `sol,shouldPanic` change that.
A line that starts with `# ` inside the block is part of the test but hidden from the rendered docs. A doc comment before something that cannot carry one (an expression, a statement) is `MisplacedDoc`.
**Tests.** `#[test]`, `#[shouldPanic]`/`#[shouldPanic("text")]`, `#[ignore]`/`#[ignore("reason")]` (skipped unless asked for) apply to functions of `test_*.sol` files. There is no fixture syntax: shared setup is a plain helper function, and cleanup is a `Drop` guard (5.16).
**Benchmarks.** A `bench_*.sol` file is a test-like file whose `#[bench] name(b &mut Bencher)` functions call `b.iter(Fn{=> ..})`; they run only under `sol bench`.
`#![name(args)]` at the very top of a file applies to the whole file. Attributes may not appear before an expression.

```
ok   #[inline] add() int => 1
ok   #![if(test)]
ok   #[if(test)]
     import crate.{spanTests}
ok   pub enum MolFaultKind(
         #[display(f"{it.0}")]
         Reader(#[from] PathError),
         #[display(f"{it.0}")]
         Token(#[from] TokenFaultKind),
     )
ok   struct MolFault(
         span Span,
         #[if(debug)]
         backtrace Backtrace,
     )
err  x := #[inline] 1          // not before an expression
```

### 5.12 unsafe and zeroed [later]

```
unsafe_block = 'unsafe' block                    // an expression; its value is the block's value
```

`zeroed<T>() T` is a prelude function (`core`) that returns a value of `T` whose bytes are all zero. It is an ordinary `unsafe` function (2.2): zero bytes may break a type's invariants
(a reference, a `NonZero`, an enum without a zero tag), so it is called inside an `unsafe` block or an `unsafe` function. It is a function, not syntax, and it replaces deferred declarations.
A primitive needs no zeroing: its default cast is zero already (`u8.()` is `0`, `bool.()` is `false`).

```
ok   x := u8.()                                   // 0: the default value, safe
ok   buf := unsafe { zeroed<Buffer>() }           // zero-initialised
ok   unsafe readRaw(p Ptr<u8>) u8 => p.read()     // unsafe function modifier (2.2); `Ptr` is the unchecked pointer of 5.31
ok   v := unsafe { readRaw(ptr) }
err  buf := zeroed<Buffer>()                      // UnsafeCall: an `unsafe` function is called in `unsafe`
```

### 5.13 compile-time code and reflection [later]

A function marked `const` already runs at compile time when it is called in a constant context (as in Rust). This section adds the **compile-time statements** and the type reflection that replace macros.
sol has no macros; derive-like helpers, id types and string enums are ordinary traits whose default methods use reflection.

```
const_stmt  = 'const' ( if | for | match | block )          // only valid where a statement or expression is; `const` is not a modifier here
type_info   = type_path '.' 'type'                                                    // `This.type`, `Point.type`, `List<int>.type`
```

- **`X.type`** is a postfix keyword member (like `.copy`, O13). `X` is a type (a path, `This`, or a generic instance); the value is the compile-time `TypeInfo` of that type. No method name is taken,
  so a type may still declare its own `info`. A `TypeInfo` (or `FieldInfo`, `VariantInfo`, `AttrInfo`, `type`) value **exists only at compile time**: storing it in a runtime variable, field or return value is `RuntimeTypeInfo`.
- **`const if` / `const for` / `const match` / `const { .. }`** are evaluated by the compiler. The condition, iterable or scrutinee must be a compile-time value. A `const if` keeps only the taken branch (the other is not
  type-checked), a `const for` is **unrolled** (its body is copied once per element, with the loop bindings as compile-time constants), a `const match` keeps only the matching arm.
  They may appear in any statement or expression position of any function body, not only in `const` functions: the function is then specialised per type it is generated for.
- **`const for` inside a `match`** generates one arm per iteration (`arm_item`, 5.6), so a `match` can list the variants of an enum without writing them.
- **`constPanic(msg) never`** is a prelude function that stops compilation with `msg` at the use site (fault `ConstPanic`, 5.29); it is the way a derivable trait rejects a type it cannot handle.
  A call to it is always evaluated by the compiler, in the instance where it is kept: inside a `const if` / `const match` branch it fires only for the types that reach that branch. It needs no statement form.
  In a `const` function an ordinary branch counts too: `if n > 0 { n } else { constPanic("..") }` fires when the compiler runs that branch. In a function that is not `const`, every call that no `const` statement drops fires.
- **Limits.** Compile-time code cannot do IO or call non-`const` functions (`NotConst`), must terminate (a step limit gives `ConstFuelExhausted`, 5.29) and can only produce function bodies and values: it cannot declare items or textually rewrite code.
  Its bindings follow the naming rules of 4.1. It can however **compute types** (next bullet); a computed type is an anonymous value, not a declared item.
- **Computing types.** A value of type `type` is an ordinary compile-time value, and `const` code may build new ones with prelude `const` functions: `tupleOf([..]type) type`, `namedTupleOf([..](str, type)) type`,
  `optionOf(type) type` (`?T`), `arrayOf(type, uint) type` (`[N]T`), `sliceOf(type) type` (`[]T`), `refOf(type) type` (`&T`) and `T.type.ty()` back from a `TypeInfo`. Computed types are **structural**: the same inputs give the same type,
  they have no name, no methods of their own and no impls beyond what their parts have (a tuple of `Clone` types is `Clone`). A `const` binding whose value is a type may then be used in type position, and by O15 its name is PascalCase:

  ```
  const Slots := tupleOf([for f in This.type.fields() => optionOf(f.ty)])      // (?A, ?B, ?C) for a struct with fields a A, b B, c C
  mut slots Slots := Slots.()                                                // the default cast: every slot None
  const for i, field in This.type.fields() { slots[i] = Some(readField(field)) }  // a tuple indexed with a compile-time integer selects that element
  ```

  Indexing a tuple or named tuple with a **compile-time integer** (`t[i]` where `i` is a `const for` index or a literal) selects that element, as `t.0` does for a literal; a runtime index is `RuntimeTupleIndex`.
  A computed type stands in **bodies only**: in a signature, a field or another declaration it is `ComputedTypeInSignature`, so a declaration is read without running `const` code.
  Items (`struct`, `enum`, `trait`, functions, impls) still cannot be produced by `const` code.
- **`type` as a type.** `type` in type position means "a type, known at compile time": `FieldInfo(name str, ty type, ..)`. A parameter or field of type `type` makes the function compile-time only.
- **Type values as arguments.** A `type` value may be used wherever a type is written, including generic arguments: `map.nextValue<field.ty>()`, `Slots.()`, `get<Slots>(..)`. The token scan of rule 5b already accepts such a path (`field.ty`, `info.inner`);
  the argument must be a compile-time `type` value (`NotATypeValue`), so it only appears in `const` code and in bodies generated from it.
- **Deriving.** An empty `impl Debug{}` (or the stacked `impl(Debug, Clone) {}`, 2.3) is valid when every required method of the trait has a default body; a default body that uses `This.type` is generated per implementing type.
  `This` is the implementing type inside the trait's default bodies.
- **Associated constants.** A trait may declare `const NAME Type [=> default]`, an impl gives or overrides it with `const NAME Type => expr`; it is read as `Type.NAME` (also `This.NAME`).
- **Library API (not syntax).** The prelude defines `TypeInfo` as an enum `Struct(StructInfo) | Enum(EnumInfo) | Distinct(DistinctInfo) | Primitive(str)` with `name()`, the bare name (`Map`, which the generated `Debug` prints), and `fullName()`, with the package path and the type arguments, plus
  `FieldInfo(name, ty, attrs)`, `VariantInfo(name, payload ?PayloadInfo, value ?ConstValue, attrs)` (an enum with any payload is serialized in the union format, one without in the enum format; values never reach serialization), `AttrInfo(name, args)`, `attrs.attr("name")` (finds an attribute by name), `field.get(value)` on a `FieldInfo` (the field it describes, of the struct that the reference `value` refers to: `field.get(this)`; compile-time only)
  and the cast `This.(variantInfo)` (builds a payload-less variant of the enum `This`). `StructInfo`/`EnumInfo` also give `fields()`, `variants()`, `fieldNames() [&]&'static str`, `variantNames() [&]&'static str`;
  `attrs.skips(Trait)` is true for `#[skip(Trait)]` (5.14); and `T.type.construct(slots) Res<T, &'static str>` builds a struct from a tuple of `?FieldType` slots in declaration order: a `None` slot takes the field's `#[default]`,
  or `Type.()` when the field is skipped, otherwise the result is `Err(fieldName)`. It is the one way for `const` code to create a value of a type it only knows by reflection.

```
ok   const MAX := 10                               // modifier (rule 1)
ok   const if This.type.isEnum() { a() } else { b() }
ok   const for field in This.type.fields() { f.write(field.name) }
ok   debug(&this, f &mut Formatter&) Res<none, FmtError> => const match This.type {
         .Struct(info) => { const for field in info.fields() { f.write(field.name) } },
         _ => constPanic(f"cannot derive Debug for {This.type.name()}"),
     }
ok   match this { const for v in info.variants() { This.(v) => v.attrs.attr("str") } }     // one arm per variant
ok   BinaryOp::impl(Debug) {}
err  x := Point.type                                // a TypeInfo cannot be stored at runtime (RuntimeTypeInfo)
ok   const Slots := tupleOf([optionOf(int), optionOf(str)])      // a computed type, usable as `Slots`
err  const error("no")                             // no statement form: call `constPanic("no")`
err  const Point2 := struct(x int)                  // const code cannot declare an item (a `struct` is only an item)
```

### 5.14 implicit traits [later]

Some traits are added to a type **without writing anything**. A trait marked `#[implicit]` is implemented for every type declaration (struct, enum, `distinct` type) of every crate, unless the type
excludes it or one of its children cannot have it. The attribute may name the kinds of type it covers: a trait marked `#[implicit(distinct)]` is implicit for `distinct` types only.

| implicit for | traits |
|---|---|
| every type declaration | `Clone`, `Debug`, `Hash`, `PartialEq`, `Eq` |
| `distinct` types only | `PartialOrd`, `Ord` |

The list is data in the prelude, not compiler knowledge. Everything else is written on the type, usually as an empty impl whose body is generated (5.13): `Person::impl(PartialOrd, Ord, Serialize) {}`. Deliberately **not** implicit:
`AutoClone`, because it changes move semantics; `PartialOrd` and `Ord` of structs and enums, because the generated order is the declaration order, so swapping two fields would silently change every sort;
`Serialize` and `Deserialize`, because they write out private fields and build values around the type's constructors.

```
implicit  = '#[' 'implicit' [ '(' sep(kind, ',') ')' ] ']'                                // on a trait, `std` only; without a list: every kind
kind      = 'struct' | 'enum' | 'distinct'
exclude   = '#[' 'no' '(' sep(path, ',') ')' ']'                                          // on a type declaration
skip      = '#[' 'skip' '(' sep(path, ',') ')' ']'                                        // on a field or a variant payload type
debug     = '#[' 'debug' '(' expr ')' ']'                                                 // on a type declaration, a field, a variant or a variant payload type
switch    = '#![' 'implicit' '(' 'none' ')' ']'                                           // crate level, in the root file
```

1. **What is generated.** An implicit impl is exactly the empty `impl Trait{}` of 5.13: the trait's default bodies are generated per type with reflection. A trait whose required methods have no
   default body cannot be `#[implicit]` (`ImplicitNeedsDefaults`). The attribute is **for `std` only** (`ImplicitOutsideStd`, like `OperatorOutsideStd`, 5.15): a trait of another crate may have
   reflection default bodies, but each type asks for it with `Point::impl Loggable {}`, so no crate generates code over the private fields of a type that did not agree to it.
   An argument that is not a kind is `UnknownImplicitArgument`, also in the crate switch (rule 7).
2. **Children decide.** The impl exists only if **every** field and payload type, or the base type of a `distinct` type, has the trait (primitives, `str`, `[..]T`, `*T`, `&T` and so on according to the library). A type with a child that lacks the trait
   silently does **not** get the implicit impl, with no fault: this is why a struct with an `f64` has `PartialEq` but not `Eq` or `Hash`, why a `distinct Person` has `<` only if `Person` has it, and why a struct holding an `&mut T` is not `Clone`.
   `&T` and `&mut T` have `PartialEq`, `Eq`, `Hash`, `PartialOrd` and `Ord` when `T` does, by what they point at, as in Rust (O179): a `Token&(text &str, ..)`
   compares its texts, and so does `r1 == r2` on two `&str`.
   Generic types get the impl conditioned on their arguments (`Wrapper<T>` is `Clone` iff `T` is). Recursive types are checked coinductively (a type is not its own excluded child).
   A fault about a missing trait names the whole chain to the cause: "`App` has no `Debug`: `App.session`, `Session.token`, `Token` has `#[no(Debug)]`".
3. **Excluding.** `#[no(Clone, Debug)]` on a type removes those traits from it. Because of rule 2 the exclusion spreads to every type that contains it. Excluding a trait the type does not get anyway is fine.
4. **Overriding.** Any explicit `impl Trait{..}` or `impl(Trait, ..) {}` replaces the implicit one **for the types it names**: `Point::impl Debug{..}` replaces it for `Point`, `Wrapper<int>::impl Clone{..}` for `Wrapper<int>` only, while `Wrapper<str>` keeps its implicit `Clone`. An implicit impl is a fallback for the types no named or provided (2.9) impl of that trait matches. A **blanket** explicit impl (`<T: Display> T::impl Clone{..}`) never suppresses an implicit impl and loses to it (5.26). The explicit empty `impl Debug{}` is **strict**: if a child lacks `Debug` it is a fault
   (`CannotDerive`), unlike the silent implicit form. On a generic type the bounds are **written, never inferred**, as for an impl with a body: `Pair<T>::impl PartialOrd {}` is `CannotDerive`, because `T` is not known to have `PartialOrd`;
   write `Pair<T: PartialOrd>::impl PartialOrd {}`. The bounds of a head hold for every trait of a stacked form, so traits that need different bounds are separate impls.
5. **Dependent traits.** `Eq` is implicit for a type only if `PartialEq` is also implicit there (not hand-written); likewise `Hash` needs `Eq`, and `Ord` needs `PartialOrd` and `Eq`. Overriding one of them therefore suppresses
   the implicit traits that depend on it, so a hand-written `PartialEq` never gets an implicit `Hash` or `Eq` that disagrees with it. Write the dependents yourself too. An explicit impl is trusted, as in Rust: a hand-written
   `PartialOrd` next to a generated `PartialEq` (or the other way round) is accepted, and that the two agree is up to the author.
6. **Skipping a field.** `#[skip(Debug, Serialize)]` on a field (or a variant payload type) leaves that field out of the listed traits' generated bodies **and** takes it out of the child rule 2 for them:
   a skipped field need not have the trait. What "left out" means is decided by the trait's default body through reflection (`field.attrs.skips(Trait)`); the prelude traits do this:
   `Debug`, `Serialize`, `PartialEq`, `PartialOrd`, `Ord`, `Hash` ignore the field; `Clone` and `Deserialize` fill it with `Type.()` (the default value), so the field's type must have a default
   (otherwise `CannotDerive`). `#[skip(..)]` also applies to an explicit `impl Trait{}`. Skipping a trait the type does not get anyway is fine; naming something that is not a trait is `UnknownTrait`.
7. **Crate-level switch.** `#![implicit(none)]` in the crate root file turns implicit impls off for the types of that crate: every trait is written (`impl(Debug, Clone) {}`). There is no form that limits who can use an implicit impl:
   an impl, implicit or not, is always as visible as its type. A library that wants to keep a trait when its fields change writes the strict impl (rule 4), which faults in the library itself.
8. **Where and when.** An implicit impl has the visibility of the type, includes private fields, and is only generated when something uses it (monomorphisation), so unused ones cost nothing.
   It belongs to the package of the type, so the duplicate-name and orphan rules do not apply to it.
9. **Replacing debug text.** `#[debug(expr)]` gives the text that the generated `Debug` (implicit or an empty `impl Debug{}`) writes, as `#[display(..)]` does for `Display`. On a field or a payload type it replaces the value and keeps the name, and `it` is that field;
   on a type or a variant it replaces the whole text, and `it` is the value. What it replaces need not have `Debug` (rule 2). It hides a secret where it is declared, so every type that contains it stays printable. It affects `Debug` only.
   Where it would do nothing it is `UnusedDebugAttribute`: the type has a hand-written `Debug` or `#[no(Debug)]`, or the same field has `#[skip(Debug)]`.

```
ok   pub struct Point(x int, y int)                      // Clone, Debug, Hash, PartialEq, Eq all implicit; no `<`, no Serialize
ok   Point::impl(PartialOrd, Ord, Serialize, Deserialize) {}      // asked for; generated: `<` compares x, then y
ok   pub type UserId := distinct u64                     // also PartialOrd and Ord: a `distinct` type whose base has them
ok   #[no(Clone)] pub struct Lease(id int)
ok   pub struct Session(id int, lease Lease)             // no Clone: its child `Lease` excludes it (rule 3), not a fault
ok   pub struct Reading(value f64)                       // PartialEq; no Eq, Hash (`f64` lacks Eq)
ok   pub struct Account(id int, #[skip(Debug, Serialize)] token str, #[skip(Clone, Deserialize)] cache Cache)     // `token` never printed or saved; `cache` is `Cache.()` in clones and loaded values
ok   pub struct ApiKey(#[debug("***")] key str)          // prints `ApiKey(key: ***)`, also inside other types
ok   struct Photo(#[debug(f"{it.len()} bytes")] data [dyn]u8)
ok   #![implicit(none)]                                  // in the crate root: no implicit impls for the types of this crate
ok   Point::impl Debug debug(&this, f &mut Formatter&) Res<none, FmtError> => f.write("point")      // overrides the implicit Debug
ok   Point::impl PartialEq { eq(&this, o &This) bool => this.x == o.x }                // no implicit Eq/Hash for Point from now on (rule 5)
ok   Pair<T: PartialOrd>::impl PartialOrd {}             // the bound is written
err  Pair<T>::impl PartialOrd {}                         // CannotDerive: `T` is not known to be `PartialOrd`
err  a := Point(x: 1, y: 2) < Point(x: 2, y: 1)          // without the impl above: a struct has no implicit PartialOrd
err  Reading::impl Eq {}                                 // CannotDerive: the child `f64` is not `Eq`
err  struct B(#[skip(Clone)] handle Handle)               // CannotDerive: skipping Clone needs `Handle.()`, `Handle` has no default
err  #[no(NoSuchTrait)] struct A()                       // `no(..)` must name a trait (UnknownTrait)
err  #[implicit] pub trait Loggable { }                  // ImplicitOutsideStd: only `std` marks a trait implicit
err  #![implicit(crate)]                                 // UnknownImplicitArgument: the switch is `none` only
err  #[no(Debug)] struct Pin(#[debug("***")] code int)   // UnusedDebugAttribute: `Pin` has no generated Debug
```

---

### 5.15 operators and conversions [later]

Operators are syntax for prelude traits; the parser only sees the table in section 5 and knows nothing of the traits.
Which method an operator calls is written in the prelude itself, with `#[operator("..")]` on the trait method (O143, below the table).

| operator | trait (method) | notes |
|---|---|---|
| `+` `-` `*` `/` `%` | `Add<R = This>` (`add`), `Sub` (`sub`), `Mul` (`mul`), `Div` (`div`), `Rem` (`rem`) | `type Output`; `a + b` is `Add.add(a, b)` |
| `&` `\|` `^` `<<` `>>` | `BitAnd` `BitOr` `BitXor` `Shl` `Shr` | same shape |
| `**` | `Pow` (`pow`) | same shape; a root is the method `x.root(n)`, not an operator |
| prefix `-` `!` | `Neg` (`neg`), `Not` (`not`) | `!` is logical on `bool`, bitwise on integers |
| `+=` `-=` .. `>>=` | `AddAssign` (`addAssign(&mut this, rhs R)`) .. | falls back to `a = a + b` through the plain trait when no `*Assign` impl exists (O54) |
| `==` `!=` | `PartialEq<R = This>` (`eq`, `ne`) | takes both sides **by reference**, never moves them; `ne` defaults to `!eq` |
| `<` `<=` `>` `>=` | `PartialOrd<R = This>` (`lt`, `le`, `gt`, `ge`) | default bodies call `partialCmp`, so an impl writes only that and may override one for speed (O143); `a < b < c` is `ChainedComparison` |
| `a[i]` | `Index<I>` (`index`), `IndexMut<I>` (`indexMut`) | in a place position (`a[i] = v`, `&mut a[i]`) the `IndexMut` impl is used |
| prefix `*` | `Deref` (`deref`), `DerefMut` (`derefMut`) | see below |
| `&&` `\|\|` | none | short-circuit, `bool` only |

- **Binding an operator to its method (O143).** The prelude marks each operator's method with `#[operator("<")]`, so the table above lives in sol source next to the code that runs:

  ```
  #[implicit(distinct)]
  pub trait PartialOrd<Right = This> {
      partialCmp(&this, other &Right) ?Ordering
      #[inline] #[operator("<")]
      lt(&this, other &Right) bool => this.partialCmp(other) is Some(.Less)
      ..
  }
  ```

  The attribute is **for `std` only** (`OperatorOutsideStd`, like `LangItemOutsideStd`): users overload an operator by implementing its trait, never by binding a method,
  so `T: PartialOrd` always means `a < b` works and calls `lt`. It goes on a **trait method** only (`OperatorNotOnTraitMethod`), its argument is one token of the table above,
  written as a string (`UnknownOperator`), and one operator has one method (`DuplicateOperator`). `-` is two operators with one token: on a method with only a receiver it is the prefix one (`neg`), with a parameter the binary one (`sub`). Compound assignment binds the same way (`#[operator("+=")]` on `addAssign`);
  the fallback to `a = a + b` (O54) stays a compiler rule. A missing binding is reported lazily, when typeck first meets the operator (`MissingLangItem`), so a reduced prelude for
  diagnostics tests may leave operators out. `&&`, `||` and the overflow operators of section 12 have no trait and no binding.

- **Operands.** On primitives both operands must have the same type: `int + i64` is `MismatchedOperands`, there is no implicit widening. Operands may be `&` of the primitive (O47). An integer literal takes its type from the context and defaults to `int`, a float literal to `f64`.
- **Numeric casts.** `T.(x)` between numeric primitives is the lossless widening cast only (`i64.(n)` from `i32`, `f64.(n)` from `f32`/`i32`), at every strictness level (O162); any other, such as a narrowing or float-to-int `T.(x)`, is `LossyCast`.
  `T.tryFrom(x) ?T` is the checked conversion (O44 spelling); `T.lossy(x) T` is the explicit lossy one: integers keep the low bits, float to int saturates and `NaN` becomes `0`, int to float rounds to nearest.
  `tryFrom` with a float on either side is `Some` only when `T` holds exactly `x`: `u8.tryFrom(1.5)` and `f32.tryFrom(16777217)` are `None`. A `NaN` stays one between the float types and is `None` for an integer.
- **Casts of `char`.** A `char` is a number from 0 to `0x10FFFF` without the surrogates `0xD800..=0xDFFF`, and `T.(x)` is lossless here too:
  - **Out:** `u32.(c)`, `i32.(c)`, `int.(c)`, `uint.(c)` and wider are casts; a narrower integer is `LossyCast`, with `u8.tryFrom(c)` and `u8.lossy(c)` (the low bits).
  - **In:** `char.(byte)` from a `u8` is a cast, as each of its 256 values is a `char`. From any other integer it is `LossyCast`: `char.tryFrom(n)` is a `?char`, `None` for a surrogate, a negative number or one above the maximum.
    There is no `char.lossy`, because the low bits need not be a `char`: name the replacement, `char.tryFrom(n).None{'\u{FFFD}'}`.
    A number literal is an `int` here, as it has no number type to take from the cast: `char.(65)` is `LossyCast`, and its fix suggests `char.(65u8)` (O179).
  - **Floats:** there is no cast between `char` and a float, in either direction, and no `tryFrom` or `lossy` either (`NoCast`, O179). Go through an integer: `f64.(u32.(c))`, `char.tryFrom(u32.lossy(x))`.
  - A byte of UTF-8 text is a character only when it is ASCII: `é` is two bytes, which `char.(byte)` makes `Ã` and `©`. Read text with `s.chars()`.
- **Growable to fixed.** `[]T.(list)` turns a `[dyn]T` into a `[]T` (Rust's `into_boxed_slice`): it takes the list by value, gives unused capacity back, which may move the elements to a smaller allocation, and copies no element by user code.
- **Overflow.** `+ - *` and prefix `-` panic on overflow in debug builds and wrap in release builds, like `debugAssert`. `/` and `%` by zero, `MIN / -1`, `MIN % -1` and an integer `**` with a negative exponent always panic (in a constant: `ConstDivideByZero`, `ConstOverflow` for `MIN / -1` and `MIN % -1`, `ConstPanic` for the exponent). A shift by the bit width or more panics in debug builds.
  Integers have `checkedAdd(r) ?T`, `wrappingAdd(r) T`, `saturatingAdd(r) T`, `overflowingAdd(r) Overflowing<T>` and the same for `sub`, `mul`, `neg`, `shl`, `shr`, `pow`.
  `std.num` has `pub enum Overflowing<T>(Ok(T), Overflow(T), Underflow(T))`: past `MAX` or below `MIN`, with the value that wrapping gives; its `ok()` is a `?T`, `None` for both. For `add`, `sub` and `mul` these are the methods of traits:
  a type implements `OverflowingAdd` and gets `CheckedAdd`, `WrappingAdd` and `SaturatingAdd` from it (2.9).
- **User types.** An operator impl is an ordinary trait impl: `Vec2::impl Add { type Output := Vec2; add(this, rhs Vec2) Vec2 => Vec2(x: this.x + rhs.x, y: this.y + rhs.y) }`. Several rhs types are several impls (`impl Add<f64>`).
  Which of the comparison traits a type gets without writing them is 5.14. No operator can be invented: only the tokens of the table exist.
- **Deref.** `Deref`/`DerefMut` give `*x` and let fields and methods auto-deref through the type (O47), so newtypes and smart pointers (`*T`, `Rc`, `Arc`) work. They never coerce an argument: a `&Wrapper` is not accepted where `&Inner` is expected, write `&*w`.
- **Reborrow coercion for built-in pointers.** Where the expected type is known, a reference to a **built-in** pointer or owner converts to a reference to what it points at.
  No user code runs: every step is a pointer operation that loses nothing, so the "no hidden user code" rule above still holds (`Rc`, `Arc` and user `Deref` types keep `&*w`).

  | from | to | where it shows up |
  |---|---|---|
  | `&&T`, `&&mut T`, `&mut &T` (any depth) | `&T` | a `&str` field bound through a reference is a `&&str` |
  | `&mut &mut T` | `&mut T` | a reborrow |
  | `&*T`, `&mut *T` (the owned pointer, 5.31) | `&T`, `&mut T` | a `*Expr&` field bound through a reference is a `&*Expr&` |
  | `&[dyn]T`, `&[N]T` | `[&]T` (from `&mut`: `[&mut]T`) | `&program` passed as a slice (`&[]T` already is `[&]T`, 3.3) |
  | `&mut []T`, `&mut str`, and a generic `&T` / `&mut T` of an owner (3.3) | the view: `[&]T` / `[&mut]T`, `&str` / `&mut str..` | `&mut text` passed as a `&str` |

  The coercion sites, also those of trait objects (5.18): call and method arguments, struct-literal fields, a `return` or tail value, a declaration with a type,
  and elements of a typed array. A coercion is never used to infer a generic argument: `f<T>(x &T)` called with a `&&str` takes `T = &str`, as written. Steps compose:
  `&&*T` reaches `&T`. Nothing else converts: a value never becomes a reference (`f(owned)` stays an error, write `&owned`).

```
ok   .Neg(inner) => this.eval(inner)        // `inner &*Expr&` becomes `&Expr&`
ok   this.call(name, args)                  // `name &&str` becomes `&str`, `args &[dyn]Expr&` becomes `[&]Expr&`
ok   env.run(&program)                      // `&[dyn]Stmt&` becomes `[&]Stmt&`
ok   s &str := &&"a"                        // a typed declaration is a site
err  greet(owned)                           // a value never becomes a reference: write `&owned`
err  take(&rc)                              // `&Rc<T>` is not `&T`: `Rc` is a library `Deref`, write `&*rc`
```
- **`?` and `#[pass]`.** Postfix `?` is not tied to `Res` and `Option`: it works on any enum that marks its early-exit variants with the attribute `#[pass]` (5.11). The prelude defines the two common ones that way:

  ```
  pub enum Option<T>( Some(T), #[pass] None )
  pub enum Res<T, E>( Ok(T), #[pass] Err(E) )
  pub enum TryRes<T, E, N>( Ok(T), #[pass] Err(E), #[pass] NotValue(N) )     // a user type with two exits
  ```

  1. **The value variant.** Exactly one variant of the enum is unmarked (`NoValueVariant` / `ManyValueVariants`, at the `?`). `x?` evaluates to its payload when `x` is that variant (`none` when the payload is `none`).
  2. **The exits.** If `x` is a `#[pass]` variant `V(p)`, the enclosing function (or closure, never an `.else{..}` block, which acts on the enclosing function, 5.8) returns early with the **same-named variant of its own return type**, which must exist and be marked `#[pass]` there.
     The payload goes through the cast: `V(R.(p))`, where `R` is the payload type of the target variant (`From`, 2.4; the identity when the types are equal). `#[from]` (5.11) generates those casts. A `none` payload converts to `none` (`None` stays `None`).
  3. **Mismatch.** A function whose return type is not a `?` enum, or has no matching `#[pass]` variant of that name, is `QuestionMismatch` (`opt?` in a function returning `Res`, or `tryRes?` in one returning plain `Res` because it has no `NotValue`). Use `opt.okOr(err)?` to move from an option to a result.
  4. **Not a `?` type.** `?` on an enum without any `#[pass]` variant is `NotTryType`.
  5. **The attribute** is on variants only (`#[pass]` elsewhere is `MisplacedPassAttribute`), may be used on any number of variants, and does not change matching, construction or `.else{..}`.

- **`From` is the cast.** `impl From<T> { This.(v T) => .. }` *is* the cast `This.(v)` of 2.4, so there is one conversion mechanism. `Into<T>` is blanket over it and `v.into()` infers the target from the expected type (`UntypedInto` when there is none).

```
ok   total := a + b * 2
ok   i64.(small) + big                      // widening cast, same operand types
ok   u8.tryFrom(n).Some{it}.else{ return Err(.Overflow) }
ok   u8.lossy(n)
ok   a[i] = 1                               // IndexMut
ok   total += 1.5                           // AddAssign, or Add when only that exists
err  small + big                            // MismatchedOperands: int vs i64
err  u8.(n)                                 // LossyCast: use tryFrom or lossy
ok   char.(65u8)                            // 'A'
ok   char.tryFrom(0x1F600)                  // Some('\u{1F600}')
ok   char.tryFrom(0xD800)                   // None: a surrogate
err  char.(n)                               // LossyCast, `n u32`: use char.tryFrom
err  char.(65)                              // LossyCast: the literal is an `int`; write char.(65u8) or 'A'
err  f64.(c)                                // NoCast: no cast between `char` and a float; write f64.(u32.(c))
err  u8.('a')                               // LossyCast: use u8.tryFrom or u8.lossy
err  a < b < c                              // ChainedComparison
err  opt?                                   // QuestionMismatch in a function returning Res
ok   tryValue?                              // TryRes in a function returning TryRes<U, F, M>: Err(F.(e)), NotValue(M.(n))
err  tryValue?                              // TryRes in a function returning Res: no `NotValue` there, QuestionMismatch
```

### 5.16 destruction [later]

- **`Drop`.** `trait Drop { drop(&mut this) none }`, never implicit and never derived. It runs exactly once when a value goes out of scope still owned. It cannot be called as a method (`ExplicitDrop`).
  `AutoClone` is `trait AutoClone: Clone {}` (Rust's `Copy`): a move of the value copies its bits, and `.copy` is the same bit copy. The types that are
  `AutoClone` without an impl are the primitives, `&T`, `Ptr<T>`, `PtrMut<T>`, the C types, and tuples, `?T` and `Res` whose parts are; a declared type says `impl AutoClone {}`, and every part of it has to be `AutoClone` too (`CannotDerive`), and the type has to be `Clone` (`BoundNotMet`: a struct holding an `&mut T` is not).
  A type is `Drop` **or** `AutoClone` (`DropAutoClone`), and a value of a `Drop` type cannot be taken apart by a move pattern (`MoveOutOfDrop`); matching by reference is fine.
- **Order.**
  1. Locals and parameters drop in **reverse declaration order** when their scope ends, on every exit: the end of the block, `return`, `break`, `continue`, `?` and a panic (panics unwind). A panic inside `drop` while unwinding aborts the process.
  2. A temporary drops at the end of the statement that created it; a value bound with `_ := expr` is not bound and drops at once.
  3. After a type's own `drop`, its fields drop in **declaration order**; the elements of an array drop in index order; a variant drops its payload.
  4. Assignment `a = b` drops the old value of `a` after `b` is evaluated, also through a `&mut`. Writing through a `PtrMut<T>` (`p.write(v)`) drops nothing: the memory may hold no value yet.
  5. A value that has been moved is not dropped by the place it came from. The checker tracks moves, including conditional ones (the implementation keeps flags; not visible in the language).
- **Library.** The prelude has `drop(value T)` (takes the value and ends its life early), `forget(value T)` (leaks it without running `drop`, safe), and `onExit(f Fn() none)` which returns a guard that runs `f` when it drops.
  There is **no `defer` statement**: a guard bound to a name is the same thing and its position in the drop order is visible (`cleanup := onExit(Fn{=> file.flush() })`); `onExit(..)` as a bare statement drops at once and is `UnusedGuard`.
- **`zeroed`.** A `zeroed<T>()` value of a `Drop` type (5.12) drops like any other, so it must be a valid value by the time it drops; `forget` is the escape hatch.

```
ok   Connection::impl Drop { drop(&mut this) { this.socket.close() } }
ok   guard := onExit(Fn{=> log("done") })             // runs at the end of the scope
ok   drop(connection)                               // earlier than the scope end
err  connection.drop()                              // ExplicitDrop
err  Conn::impl(AutoClone, Drop) {}                  // DropAutoClone
err  Conn(socket:) := conn                          // moving the field out of a Drop type: MoveOutOfDrop (by-reference match is fine)
```

### 5.17 control flow extras [later]

- **Labels.** A loop may start with a label, a lifetime-shaped token and a colon: `'outer: for row in rows { for cell in row { if cell == 0 { continue 'outer } } }`.
  `break 'outer [expr]` and `continue 'outer` act on the named loop; without a label they act on the innermost. A label is only a name for the loop (the lexer yields `LIFETIME`; a statement that starts with `LIFETIME ':'` is a label, token-only decision).
  Labels live in their own namespace, so they never clash with lifetimes, and unlike locals (4.1, O136) a label may not reuse a visible label (`ShadowedLabel`). Faults: `UnknownLabel`, `LabelOnNonLoop` (a label before anything that is not `for` or a block, 5.37), `BreakOutsideLoop`.
  A label cannot cross a closure or function boundary.
- **Match guards.** `pattern if cond => body` is already in the grammar (5.6). The guard sees the arm's bindings **by reference** and cannot move them. An arm with a guard does not count towards exhaustiveness.
  An or-pattern with a guard applies the guard to whichever alternative matched.
- **Exhaustiveness.** A `match` must cover every value of the scrutinee: a missing case is `NonExhaustiveMatch` and names the first uncovered pattern. Integers, `char` and `str` need a `_` arm (or a range that covers the type). An arm that can never match because earlier arms cover it is the warning `UnreachableArm`.
  A `const match` (5.13) must also be exhaustive, over the compile-time value.
- **Irrefutable bindings.** `:=` and parameters accept irrefutable patterns only (tuple, named tuple, struct, slice of fixed length): `(a, b) := pair`, `Point(x:, y:) := p`. A refutable pattern is `RefutableBinding`; use `x is pattern`, a `match`, or `.else{..}` (5.8) instead.
  A struct pattern names every field it binds (`Point(x:, y:)`, `Point(x: px, ..)`); a positional one (`Point(a, b)`) is `PositionalStructPattern`, in every pattern position (O146).

```
ok   'outer: for row in rows { for cell in row { if cell == 0 { break 'outer } } }
ok   match n { 0 => "zero", k if k < 0 => "negative", _ => "positive" }
err  for x in xs { break 'missing }                       // UnknownLabel
err  'a: for x in xs { 'a: for y in ys { } }              // ShadowedLabel
err  match n { 0 => 1 }                                    // NonExhaustiveMatch: `_` is missing
err  Some(x) := maybe                                      // RefutableBinding
err  Point(a, b) := p                                      // PositionalStructPattern: write `Point(x: a, y: b) := p`
```

### 5.18 trait objects and variance [later]

- **`Sized`.** `Sized` is a prelude marker trait for types whose size is known: everything except the unsized types `str..`, `[..]T` and `dyn Trait` (3.3), which exist only behind a pointer. It is automatic and never written in an impl.
  Every **type parameter** is `Sized` unless it says `T: ?Sized` (the one maybe-bound), so `describe<T: ?Sized>(x &T)` accepts `&str..` and `&dyn Shape`. In a **trait**, `This` is `?Sized` by default (the implementor may be unsized); in a struct, enum or `impl` for a concrete type it is sized.
  A method that moves or returns `This` by value, or takes a `this` by value, needs `where This: Sized` (`UnsizedByValue`); the compiler states the missing bound, it does not infer it.
  **Except** where the method is out of the trait object anyway (no receiver, type parameters, `This` beyond the receiver; next bullet): there the bound is implied (O180), so
  `unit() This` and `combine(&this, other &This) ?This` need no clause and `dyn Combine` stays legal. In practice `UnsizedByValue` is left for a `this` taken by value (`into(this) T`).
- **Object safety.** A method is **in** a trait object unless it is out. It is out when it says `where This: Sized`, or when it has no receiver or has type parameters (these imply the same exclusion and need no attribute), or when it names `This` beyond its receiver (`eq(&this, other &This)`): the object no longer knows that type. An excluded method stays callable on a concrete type, and calling it through `dyn` is `NotCallableOnDyn`.
  A trait is `NotObjectSafe` only when an object could not exist at all: it has an associated constant, or an associated type that the `dyn` spelling does not fix (`dyn Iterator` needs `Item = T`, `UnspecifiedAssocType`).
- **Pointers.** A trait object is unsized (`dyn Shape`, like `str..`, 3.3) and lives behind a pointer: `&dyn Shape`, `&mut dyn Shape`, `*dyn Shape` (owned heap), `Rc<dyn Shape>`, `Arc<dyn Shape>`. Extra bounds join with `+`: `Arc<dyn Shape + Send>`.
- **Coercion.** A pointer to a concrete type becomes a pointer to a trait object only where the expected type names it, at the coercion sites of 5.15: an argument, a field initialiser, a `return` or tail value, a declaration with a type, an element of a typed array (`s &dyn Shape := &circle`). It is never inferred from use (consistent with O45: no hidden conversions). A type without the impl is `BoundNotMet`.
  Upcasting to a supertrait (`&dyn Sub` to `&dyn Super`) is allowed the same way. Marker supertraits can be dropped (`dyn Shape + Send` to `dyn Shape`).
- **Methods.** A call through a trait object is dynamic dispatch. `.copy` on a `*dyn T` needs `T` to offer a method that returns a fresh `*dyn T` (the library has none, a trait writes it); there is no automatic clone of objects.
- **Variance.** `&'a T` is covariant in `'a` and `T`; `&'a mut T` is covariant in `'a` and invariant in `T`; `Fn(A) R` is contravariant in `A`; everything else follows from its fields. Variance is inferred; there is **no declaration syntax** and an unused type parameter is invariant (O54).
- **Defaults.** A generic parameter may default (`<R = This>`, 3.1); an associated type may not (`AssocTypeDefault`). A defaulted parameter of a function or trait that nothing decides
  takes its default **before** the literal defaults of 5.24 (O180): `x == 3` with `x uint` gives `3` the type `uint` through `PartialEq<Right = This>`, and
  `assertEq<L, R = L>(xs.len(), 3)` does the same through `R = L`. There are no negative bounds and no specialization: two impls that can overlap are `OverlappingImpl` (5.26).

### 5.19 program entry and statics [later]

- **`main`.** A binary crate (`kind = "bin"`, PROJECT.md) has exactly one `pub main` in its root package: `main()` or `main(sys System)`, each optionally returning `Res<none, E>` where `E: Display` and optionally `async` (5.22). `System` holds the capabilities (11.1): the file system, the network, processes, environment variables, standard input, the clock and randomness are reached only through it. With `Res`, `Err(e)` prints `e` to the error stream and exits with code 1; returning normally exits 0.
  The arguments come from `std.env.args()` (ambient, 11.1), a different exit code from `std.process.exit(code int) never`. A second one is `DuplicateItem`. Faults: `MissingMain`, `BadMainSignature`, `MainInLibrary`.
- **Constants.** `const NAME T := expr` (2.5) is a compile-time value; the initialiser is `const` code (5.13), and two constants that need each other are `ConstCycle`. Whether the value is **inlined** or has **one address** depends only on its type (next bullet).
- **`Static` types.** `Static` is a marker trait of the prelude (`trait Static: Sync {}`). A `const` whose type implements it is **not inlined**: it is one value with one address for the whole program (never dropped), and every use refers to that value.
  Every other `const` is a plain value that may be copied into each use. The prelude implements `Static` for exactly the types where identity matters, the interior-mutable ones: `Atomic<T>`, `Mutex<T>`, `RwLock<T>`, the `Sync` forms of `OnceCell<T>` and `Lazy<T>` (`std.sync`; the one-thread ones of 5.20 are not `Sync`, so not `Static`); a user type opts in with `impl Static {}` (it must be `Sync`, `NotSync`).
  There is therefore **no `static` keyword and no `static mut`**: a `const` of a `Static` type cannot be assigned (`AssignToConst`), moved or copied out (`MoveOutOfStatic`; take `&COUNT` or call a method), and mutation goes through its own interior mutability.
  `const COUNT Atomic<uint> := Atomic.(0)` and `const CONFIG Lazy<Config> := Lazy.make(Fn{=> Config.load() })` are global state (with `Lazy` imported from `std.sync`; it runs its non-capturing closure on first use, exactly once). A `const` of any non-`Static` type holding interior mutability would be copied per use, which is why the trait exists.
- **Initialisation order.** There is no code before `main` and no initialisation order to get wrong: every `const` is computed at compile time, or lazily through `Lazy`/`OnceCell`.
- **Cycles.** Items inside one crate may refer to each other in any order and across packages, and packages of one crate may import each other. Crates may not depend on each other in a cycle (`CrateCycle`).

```
ok   pub main() { println("hello") }
ok   pub main() Res<none, MiniFault> { run(source)?; Ok }
ok   pub main(sys System) Res<none, IoError> { println(sys.fs.readToStr("notes.txt")?); Ok }
ok   const HITS Atomic<uint> := Atomic.(0)                  // `Atomic` is `Static`: one address
ok   const LIMIT uint := 10                                  // plain value, inlined
err  const HITS Atomic<uint> := Atomic.(0); HITS = other   // AssignToConst
err  names := HITS                                         // MoveOutOfStatic: write `&HITS`
err  struct Cache(items RefCell<[dyn]str>)::{ impl Static {} }      // NotSync: a `RefCell` is shared mutation without a lock
err  main(args [&]str) { }                                 // BadMainSignature: use std.env.args()
```

### 5.20 concurrency [later]

- **Model.** Ownership and borrowing prevent data races; two auto traits describe what may cross threads. `Send`: the value may move to another thread. `Sync`: `&T` may be shared by several threads.
  Both are implemented automatically when every field has them and are never written by hand, except `Type::impl unsafe Send {}` / `Type::impl unsafe Sync {}` for a type that guarantees it by other means. `Rc`, `Cell`, `RefCell` and raw pointers are neither.
- **Threads.** `std.thread.start(f Fn() T + Send) JoinHandle<T>` runs a closure on a new thread; the closure owns what it captures (it must be `'static`). `handle.join() Res<T, PanicInfo>` returns the closure's value, or the panic.
  `std.thread.scope(Fn{=> ..})` gives a `Scope` whose `start` accepts closures that borrow local data and joins them all before it returns.
- **Shared state** (`std.sync`, `std.cell`):

  | type | use |
  |---|---|
  | `Arc<T>` | shared ownership across threads (`Rc<T>` is the single-threaded one) |
  | `Mutex<T>`, `RwLock<T>` | `lock() Guard<T>`, `read()`, `write()`; the guard is `Deref`/`DerefMut` and unlocks on `drop` (5.16). **No poisoning:** a thread that panics while holding the lock releases it normally |
  | `Atomic<T>` (`T` an integer or `bool`) | `load()`, `store(v)`, `swap(v)`, `fetchAdd(v)` ..; each takes an `Order` as a defaulted last parameter, `.SeqCst` unless named (5.39) |
  | `Channel`: `channel<T>() (Sender<T>, Receiver<T>)`, `boundedChannel<T>(size uint)` | `send(v) Res<none, SendError<T>>`, `recv() Res<T, RecvError>`, `tryRecv()`, iterating a `Receiver` ends when every `Sender` is gone |
  | `Cell<T>`, `RefCell<T>`, `OnceCell<T>`, `Lazy<T>` | interior mutability on one thread (`OnceCell` and `Lazy` also have `Sync` forms in `std.sync`) |
  | `Once` | run a closure once |
  | `RcMut<T>`, `ArcMut<T>`, `ArcRw<T>` | plain aliases (2.10) of `Rc<RefCell<T>>` (`std.cell`), `Arc<Mutex<T>>` and `Arc<RwLock<T>>` (`std.sync`), so everything of the two types still works; each has the cast `This.(value T)`, which wraps the value in both: `ArcMut.(0)` is `Arc.make(Mutex.(0))` |

- **Async** (decided, not part of the 2026 core): the surface is `async` functions, postfix `.await`, structured `task { }` / `spawn { }` / `spawn.parallel { }` / `task.blocking { }`, written up in 5.22. Threads and channels of this section are complete without it.
  `.await` is a postfix keyword member like `.copy` (O13): `body := fetch(url).await?`, valid only inside an `async` function (`AwaitOutsideAsync`; there are no `async { }` blocks, 5.22). A future does nothing until it is awaited; the runtime is the only caller of `poll` (5.28), there is no executor to choose, and `task.blocking` is the way in from synchronous code (5.22).
  An `async` body is compiled like a generator (5.7): a state machine whose locals live in the future, so borrows across `.await` follow the ordinary rules and a future is `Send` only when everything it holds is. Threads and channels are complete without any of this.
- **Closures and `Send`.** A closure is `Send` when everything it captures is; capturing a non-`Send` value in `thread.start` is `NotSend` at the call.

```
ok   handle := thread.start(Fn{=> heavy(input) })
ok   counter := Arc.make(Mutex.(0)); other := counter.copy; thread.start(Fn{=> *other.lock() += 1 })
ok   counter := ArcMut.(0)                                 // ArcMut<int>, the same type as above
ok   (tx, rx) := channel<int>(); thread.start(Fn{=> tx.send(1)? })
err  thread.start(Fn{=> rc.copy })                          // NotSend: `Rc` is single-threaded
err  const LOG Mutex<Rc<int>> := Mutex.(Rc.make(1))        // NotSync: `Rc` is not thread safe
```

### 5.21 foreign functions [later]

```
extern_block = [attribute*] 'extern' STRING '(' sep(extern_fn, terminator|',') ')'       // the STRING names the ABI; only "C" exists
extern_fn    = [attribute*] [vis] [ 'unsafe' ] IDENT '(' params [ ',' '..' ] ')' [type]   // a signature only: no `where`, no generics, no body; `..` is C's `...`
```

```
#[link("c")]
extern "C" (
    // explicit: the symbol is `abs`, the sol name is `cAbs`
    #[extern(name("abs"))]
    cAbs(x CInt) CInt                              // safe by default: no `unsafe` written, callable anywhere
    // implicit: the symbol is the name itself, never mangled, because the block is `extern "C"`
    pub labs(a CLong) CLong
    unsafe free(ptr PtrMut<CVoid>)                 // `unsafe` is the optional marker: calls need an `unsafe` block
)
```

- **Importing.** Every function in an `extern "C" ( .. )` block is a foreign function: it has no body and uses the C calling convention. Its symbol is its own name, with no name mangling (the block says so), unless `#[extern(name("sym"))]` gives another symbol,
  which lets the sol name follow sol's naming rules (`cAbs` for `abs`). Items are separated by newlines like an `import ( .. )` list, and comments may sit between them. `#[link("c")]` on the block (or `#![link("c")]` for the file) names the library to link.
- **`unsafe` is optional and the default is safe.** A foreign function is safe to call unless its declaration says `unsafe`; without the word, calling it needs nothing special, and writing the declaration is the author's promise that it is safe (so mark anything that takes or returns raw pointers, or that can break memory, `unsafe`).
  An `unsafe` one can only be called inside `unsafe { .. }` or an `unsafe` function (5.12, 2.2), as with any `unsafe` function. Visibility is per function (`pub`), default the package.
- **Faults.** A `&T` or `&mut T` may be a **parameter** of a foreign function when `T` has a C layout (C gets a pointer that is never null); as a result it is `NotFfiSafe`. A body in a block is `BodyInExternBlock`; `#[extern(..)]` outside a block is `MisplacedExternAttribute`; an ABI other than `"C"` is `UnknownAbi` (Rust crates are not declared in a block, they come from `Sol.toml`, 5.44); a type in a signature that has no C layout is `NotFfiSafe`; an **enum in a return position** (or behind a pointer C writes through) is `NotFfiSafe` too, because C can hand back a tag no variant has: declare the integer and convert with `E.tryFrom(raw)` (a `Flags<E>` is fine everywhere, every bit pattern is valid); a bodiless function outside a block is `MissingBody`;
  `int`, `uint` or `char` in a C signature is `NotCType` (below).
- **Exporting.** `#[export("C")]` (optionally `#[export("C", name("sol_add"))]`) on a function with a body gives it the C calling convention and an unmangled symbol. The same layout rule applies to its signature.
- **Layout.** `#[repr("C")]` on a struct or enum gives the C layout; an enum with an integer `as` type stores its value as the tag (2.7), so a payload-free `enum E as i32 (..)` is a C enum, and `Flags<E>` (2.8) is a plain integer. `[N]T`, the integer primitives of fixed width up to 64 bits (not `int`, `uint`, `i128`, `u128`), the float primitives, `bool` and the C types below are C-compatible; `str`, `[dyn]T`, `Rc` and trait objects are not.
- **C types.** A fixed-width primitive is the C fixed-width type (`i32` is `int32_t`, `f64` is `double`). The C types whose size or sign **depends on the target** are `distinct` types of `std.ffi`
  (re-exported nowhere else): the compiler gives each its size from the `Target`, as it does for `int` and `uint`. Being `distinct`, a binding that compiles on one target compiles on every target: an `i64` is never a `CLong`, also on Linux where both are 64 bit.

  | sol | C | size on each target | lossless `T.(x)` in, from | lossless `T.(c)` out, to |
  |---|---|---|---|---|
  | `CChar` | `char` | 8 bit, signed or not by target | none (use `CChar.tryFrom` / `CChar.lossy`) | `i16` and wider |
  | `CSChar` / `CUChar` | `signed char` / `unsigned char` | 8 bit | `i8` / `u8` | `i8` / `u8` and wider |
  | `CShort` / `CUShort` | `short` / `unsigned short` | 16 bit | `i16` / `u16` and narrower | `i16` / `u16` and wider |
  | `CInt` / `CUInt` | `int` / `unsigned int` | 32 bit | `i32` / `u32` and narrower | `i32` / `u32` and wider |
  | `CLong` / `CULong` | `long` / `unsigned long` | 32 bit (Windows, 32-bit targets) or 64 bit | `i32` / `u32` and narrower | `i64` / `u64` and wider |
  | `CLongLong` / `CULongLong` | `long long` / `unsigned long long` | 64 bit | `i64` / `u64` and narrower | `i64` / `u64` and wider |
  | `CSize` / `CSSize` | `size_t` / `ssize_t`, `ptrdiff_t` | pointer-sized | `uint` / `int` and narrower | `uint` / `int` and wider |
  | `CWChar` | `wchar_t` | 16 bit unsigned (Windows) or 32 bit signed | `u16` and narrower unsigned | `i32` and wider signed |
  | `CVoid` | `void` behind a pointer | unsized | none | none |

  - **Conversions are judged over every target.** `T.(x)` (and the base cast out) is the lossless cast of 5.15 only when it is lossless on **every** target, so `CLong.(n)` of an `i64` is `LossyCast` on every target, not only on Windows:
    use `CLong.tryFrom(n)` or `CLong.lossy(n)`. Each C type has `tryFrom` and `lossy` to and from every integer and float primitive, as the integer of its size has (`CInt.lossy(2.7)` is `2`, `CInt.tryFrom(2.7)` is `None`). The same rule decides between two C types (`CLong.(cInt)`) and from a C type to a float (`f64.(cInt)`). The width of `long` and that of a pointer are judged independently, so `int.(cLong)` is `LossyCast`. `#[noBaseCast]` does not apply; these casts are the whole interface.
  - **No arithmetic.** A C type has `==`, the comparisons, `Debug` and `Display`, and no other operator (`a + b` on two `CInt` is a missing-impl fault): compute in a sol integer and convert at the call.
    Literals take a C type from the expected type like any integer type (`cAbs(-3)`), with the range check of 5.24 over every target (`LiteralOutOfRange` for `CLong` is the `i32` range).
  - **`CVoid`** is unsized and has no values: it is only written behind `Ptr` / `PtrMut` (`void *` is `PtrMut<CVoid>`, `const void *` is `Ptr<CVoid>`); reading through one is a missing-method fault, `p.cast<T>()` first. A `void` return is no return type.
  - **`NotCType`.** `int`, `uint` and `char` in the signature of a foreign function, an `#[export("C")]` function or an `extern "C" Fn` type is `NotCType`: `int` is pointer-sized, not C's `int`, and sol's `char` is a 32-bit scalar, not C's `char`.
    The fix is suggested, never safe (the meaning is the author's): `int` to `CInt` (or `CSSize`), `uint` to `CUInt` (or `CSize`), `char` to `CChar` (or `u32` for `char32_t`). A `#[repr("C")]` struct's fields follow the same rule.
- **Pointers.** `*T` is the owned heap pointer (O54), so C pointers are library types in `std.ffi`: `Ptr<T>` and `PtrMut<T>` (read and write only in `unsafe`), `CStr` (owned, NUL terminated; `&CStr` borrows it as one pointer, 5.24), `Ptr.null()`, `Ptr.isNull()`.
- **Callbacks.** A C function pointer has the type `extern "C" Fn(i32) i32` (a plain `Fn(A) R` is a sol closure type and is not FFI-safe, `NotFfiSafe`). A function **item** that has no captures and whose signature is FFI-safe coerces to it where the expected type names it (an argument, a field, `:=` with a type), the same site rule as trait objects (5.18); a closure never does, not even one that captures nothing (O68).
  C has no closures, so the usual `void *context` parameter is passed by hand as a `PtrMut<CVoid>`. Calling a value of this type is safe (the safe-by-default rule above); a pointer received from C that may be null is `?(extern "C" Fn(i32) i32)`, because `?` of a function pointer uses the null niche.
- **Variadics.** A foreign function may end its parameters in `..`, C's `...`: `unsafe printf(fmt &CStr, ..) CInt`. sol only **imports** variadic functions; it cannot define one.
  - **Where `..` may stand.** Only last, after at least one named parameter, in an `extern "C" ( .. )` block. `..` first, in a function with a body (also `#[export("C")]`), in an `extern "C" Fn` type or anywhere else is `MisplacedVariadic`.
  - **Always `unsafe`.** Nothing checks the arguments against what the function reads (a format string), so a variadic declaration must say `unsafe` (`SafeVariadic` otherwise) and every call is in `unsafe`.
  - **The extra arguments** are written in the call like any argument (`printf(c"%d\n", CInt.(n))`), positional only, and each is passed by its own static type, so its type must be known at the call
    (an unsuffixed literal has no expected type here: `UntypedVariadic`, write `CInt.(1)` or `1i32`). C promotes small types in this position, so an extra argument must already have a promoted type:
    `CInt`, `CUInt`, `CLong`, `CULong`, `CLongLong`, `CULongLong`, `CSize`, `CSSize`, `i32`, `u32`, `i64`, `u64`, `f64`, `Ptr<T>`, `PtrMut<T>`, `&CStr` and `?`/plain `extern "C" Fn` types.
    Anything else is `NotVariadicType`, with a suggested fix where a widening exists: `i8`, `i16`, `u8`, `u16`, `CChar`, `CSChar`, `CUChar`, `CShort`, `CUShort`, `CWChar` and `bool` to `CInt.(x)` (C promotes them to `int`; every value fits), `f32` to `f64.(x)`;
    a struct, `str`, `int`, `uint`, `char` and the 128-bit integers have no fix.

```
ok   extern "C" ( unsafe sqrt(x f64) f64 )                          // one-line block
ok   result := unsafe { sqrt(2.0) }
ok   #[export("C", name("sol_add"))] pub add(a i32, b i32) i32 => a + b
ok   type Compare := extern "C" Fn(Ptr<CVoid>, Ptr<CVoid>) CInt     // a C callback type (alias, 2.10)
ok   sorter(cmp extern "C" Fn(i32, i32) i32) { .. }
ok   sorter(compareInts)                                              // `compareInts` is `#[export("C")]` or any capture-free FFI-safe function item
err  sorter(Fn{a, b => a - b})                                       // NotFfiSafe: a sol closure is not a C function pointer
err  sqrt(2.0)                                                      // calling an `unsafe` foreign function outside `unsafe`
err  extern "C" ( unsafe sqrt(x f64) f64 { x } )                    // BodyInExternBlock
err  extern "Rust" ( unsafe f() )                                   // UnknownAbi: Rust crates come from Sol.toml (5.44)
err  #[export("C")] pub names() [dyn]str => [dyn]str.()             // NotFfiSafe
ok   extern "C" ( strlen(s &CStr) CSize )
ok   n := uint.(strlen(name))                                         // CSize to uint is lossless on every target
ok   r := cAbs(CInt.(small))                                          // `small i16`: widening, lossless
ok   r := i64.(labs(CLong.tryFrom(big)?))                              // `big i64`: CLong may be 32 bit, so tryFrom
ok   unsafe { free(PtrMut<CVoid>.null()) }
err  extern "C" ( abs(x int) int )                                  // NotCType: `int` is pointer-sized; suggested fix `CInt`
err  extern "C" ( putchar(c char) CInt )                            // NotCType: sol's `char` is 32 bit; suggested fix `CChar`
err  labs(CLong.(big))                                              // LossyCast: `big i64` does not fit a 32-bit `long`
err  labs(big)                                                      // type mismatch: an `i64` is never a `CLong`, also where both are 64 bit
err  CInt.(a) + CInt.(b)                                            // no `Add` for `CInt`: compute in `i32`, then convert
err  x CVoid := ..                                                  // UnsizedValue: `CVoid` lives only behind a pointer
ok   extern "C" ( unsafe printf(fmt &CStr, ..) CInt )
ok   unsafe { printf(c"%d %s %.2f\n", CInt.(count), c"items", total) }    // `total f64`
err  extern "C" ( printf(fmt &CStr, ..) CInt )                         // SafeVariadic: a variadic declaration is `unsafe`
err  extern "C" ( unsafe f(..) )                                      // MisplacedVariadic: needs a named parameter first
err  #[export("C")] sum(n CInt, ..) CInt { .. }                       // MisplacedVariadic: sol imports variadics, it does not define them
err  unsafe { printf(c"%d\n", 1) }                                    // UntypedVariadic: write `CInt.(1)`
err  unsafe { printf(c"%d\n", small) }                                // NotVariadicType: `small i16` arrives as `int`; suggested fix `CInt.(small)`
err  unsafe { printf(c"%s\n", "text") }                               // NotVariadicType: a `&str` has no NUL; write `c"text"`
```

### 5.22 async and structured concurrency [later]

The design follows the earlier Sol draft (`sol_frontend/sol-lang.md`, section 15): a built-in runtime with no setup, an explicit `async` keyword (function colouring on purpose), and **structured** concurrency, where a task cannot outlive the scope that started it.
It is not part of the 2026 core, but the surface is fixed here so nothing built now blocks it.

```
async_fn    = ... 'async' IDENT ... body                      // `async` is one more function modifier (2.2): `pub async fetch(id int) Res<str, NetFault> { .. }`
task_expr   = 'task' block | 'task' '.' 'blocking' block       // structured scope; `task.blocking` is the sync-side entry
spawn_expr  = 'spawn' block | 'spawn' '.' 'parallel' block     // start concurrent work, value is a `Task<T>`; `spawn` interleaves on the task's thread, `spawn.parallel` runs on a worker
await       = postfix '.' 'await'                              // a postfix keyword member like `.copy` (O13), never a method call
async_closure = 'async' [ 'move' ] 'Fn' '{' [ closure_params '=>' ] closure_body '}'     // the closure of 5.10 with an async body
```

`task`, `spawn`, `async` and `await` are keywords.

- **Built-in runtime.** There is no executor to pick or configure: `pub async main() Res<none, E>` is a legal entry point (5.19) and the runtime drives it. The worker count is `[runtime] threads` in `Sol.toml` (default: the core count).
- **`async` and colouring.** Calling an `async` function gives a `Future<T>` and runs nothing. `.await` runs it to completion and gives the `T`, and is only valid inside an async context: an `async` function, a `task { }` or a `spawn { }` (`AwaitOutsideAsync`). The boundary is deliberate, as in the earlier draft.
  Blocking calls inside async code (`thread.sleep`, a blocking `recv`, `Mutex.lock`) are the lint `BlockingInAsync`; a lock guard held across `.await` is an error because the guard is not `Send` (`GuardAcrossAwait`). Dropping a future that has not finished **cancels** it: its locals are dropped at the point where it stopped.
- **`task { .. }`** opens a structured scope, usable in an async context. It does not complete until every `spawn` inside has, and its value is the block's last expression.
- **`spawn { .. }`** starts concurrent work and returns `Task<T>`. The body is an async context. It may **borrow** locals of the enclosing `task` (no `'static`, no `Arc` needed), because the scope cannot end before its children; a value that the body moves out of its captures is moved, a value it only reads is borrowed (inferred like closure capture, 5.10).
  A plain `spawn` is **concurrent, not parallel**: the spawns of one `task { }` are driven together with the code around them, as part of the enclosing future (Rust's `join!`), on one thread.
  They take turns at `.await`, so they need **no `Send` or `Sync`**: an `Rc` or a `Cell` may be shared between them. Two spawns that both want `&mut x` across an `.await` are still the ordinary aliasing error.
  A spawn that never reaches an `.await` holds the thread until it ends: CPU-heavy work goes in `spawn.parallel`.
- **`spawn.parallel { .. }`** is the same, but the body runs on a worker thread of the runtime, in parallel with the task. Moved values must be `Send`, values shared by reference with other spawns must be `Sync` (both automatic, 5.20).
  It is also awaited inside its `task { }`, and gives the same `Task<T>`.
  - A `Task<T>` handle **must be awaited inside its `task { }`**: an unawaited handle is `UnawaitedTask`, there are **no detached spawns**, and fire-and-forget work is a top-level `task { }` of its own.
  - `handle.await` gives `Res<T, PanicInfo>`: a panic inside a spawn comes out as the `Err`, since it has no caller to unwind into (the same shape as `thread` handles, 5.20). A directly awaited call still propagates a panic normally.
  - `handle.cancel()` is cooperative: it sets a flag that the task sees at its next `.await`.
- **`task.blocking { .. }`** is the sync-side entry: it opens the same scope from an ordinary function, drives the spawns to completion, blocks the calling thread and yields the block's value. It is the one way from sync into async besides `async main`.
  Inside an async context it is `TaskBlockingInAsync` (a blocking wait inside code the runtime is driving is the classic deadlock). Braces are always written: `task.blocking { serve().await }`.
- **Channels.** `std.task.channel<T>() (Sender<T>, Receiver<T>)` (unbounded) and `boundedChannel<T>(size uint)`; `send` and `recv` are `async` and the receiver ends when every sender is gone (`recv` gives `?T`). The blocking twins in `std.sync` (5.20) are separate types.
- **Async closures.** `async Fn{x => fetch(x).await}` is a closure whose body is an async context; calling it gives a future: `page := f("a").await`. Its type is `async Fn(A) R` (also `async FnMut`, `async FnOnce`),
  where `R` is the **awaited** result, not `Future<R>`: the future of a call may borrow the closure's captures, which a plain `Fn(A) Future<R>` cannot say. The spelling follows `extern "C" Fn(..)`: the modifier
  stands in front of `Fn` on the value and on the type, and `async` decides by the next token (`Fn{` closure, `Fn`/`FnMut`/`FnOnce` in type position a type, `IDENT (` a function).
  - An `async` function item is also an `async Fn(..)` value: `retry(3, fetchHome)`.
  - `return` and `?` leave the closure, as in every closure (5.10); captures are inferred as usual (5.25), `async move Fn{..}` moves them all.
  - Sync code may create and pass an async closure but not await it (`AwaitOutsideAsync`); `task.blocking { f().await }` runs one.
  - There are **no `async { }` blocks**. Functions that take work to run (`timeout`, `race`, `retry`, ..) take `impl IntoFuture<T>`, which every future and every `async FnOnce() T` implement, so inline code is passed
    as an async closure: `timeout(1.sec(), async Fn{=> a().await + b().await})`. `.await` itself only takes a `Future`.
- **No `select` construct.** Racing is a library function, because futures are ordinary values: `timeout(limit, future).await` gives `Res<T, Elapsed>` and `race(a, b).await` gives `Either<A, B>` (`enum Either<A, B>(Left(A), Right(B))`) with the loser dropped, which cancels it (`std.task`, PRELUDE.md). The earlier draft had a `select { .. }` form; it adds a keyword, a statement shape and arm syntax for what two functions do, so it is not in the language.
- **No actors.** Ordinary structs and the borrow checker already serialise access to state (O61).

```
ok   pub async fetchUser(id int) Res<str, NetFault> { client.get(f"/users/{id}").await? }
ok   task {
         a := spawn { fetchUser(1).await }
         b := spawn { fetchUser(2).await }
         first := a.await.Ok{it}.Err{ panic(it) }
         second := b.await.Ok{it}.Err{ panic(it) }
     }
ok   task {
         mut seen := Cell.(0)                                         // not `Sync`: fine, plain spawns share the task's thread
         a := spawn { fetchUser(1).await; seen.set(seen.get() + 1) }
         b := spawn { fetchUser(2).await; seen.set(seen.get() + 1) }
         (a.await, b.await)
     }
ok   task {
         a := spawn.parallel { hash(&fileA) }                         // CPU work without `.await`: in parallel on workers
         b := spawn.parallel { hash(&fileB) }
         (a.await, b.await)
     }
err  task { c := Cell.(0); spawn.parallel { c.set(1) }.await }       // NotSync: a parallel spawn shares `c` with the task
ok   pub main() { greeting := task.blocking { fetchGreeting().await }; println(greeting) }
ok   pub async main() { next := timeout(1.sec(), rx.recv()).await.Ok{it}.Err{ println("timeout"); return } }
err  main() { user := fetchUser(1).await }                         // AwaitOutsideAsync
err  task { spawn { work().await } }                               // UnawaitedTask: the handle is dropped
err  pub async main() { task.blocking { work().await } }           // TaskBlockingInAsync
ok   load := async Fn{url => client.get(url).await}
ok   first := race(load("/a"), async Fn{=> sleep(1.sec()).await; "slow"}).await     // a future and an async closure, both `IntoFuture`
ok   retry<F: async FnMut() Res<str, NetFault>>(times uint, f F) Res<str, NetFault> { .. }
err  main() { f := async Fn{=> 1}; x := f().await }                // AwaitOutsideAsync
err  x := async { fetch().await }                                  // no async blocks: `async Fn{=> fetch().await}`
```

### 5.23 slice and array patterns [later]

`[p, q, ..]` is a pattern for arrays, slices and `[dyn]` arrays seen through a reference (`slot_pat` in 5.6).

- Without `..` the length must match exactly: `[]` is empty, `[a, b]` has two elements. With one `..` the pattern matches any length of at least the other slots; `..name` binds the skipped middle as a **slice** `&[..]T` (`&mut [..]T` through `&mut`).
  Two `..` in one pattern is `TwoRestPatterns`. A fixed-size array of known length is checked at compile time (`PatternLengthMismatch`).
- Elements are bound by reference when the scrutinee is a reference (the usual rule, 5.6); an array matched **by value** moves or copies its elements into the bindings, and then `..name` is not allowed (`RestOfOwnedArray`): match a slice instead.
- Exhaustiveness counts lengths: `[]`, `[x]` and `[x, ..]` cover every slice; `[a, ..]` alone is `NonExhaustiveMatch`.

```
ok   match items { [] => "none", [one] => "one", [first, ..rest] => f"{first} and {rest.len()} more" }
ok   match &line { [.., last] => last, [] => ' ' }
ok   if &words is [cmd, ..args] { run(cmd, args) }
ok   [a, b, c] := &triple_array                  // `:=` needs an irrefutable pattern: the length is fixed, so this is fine
err  match items { [a, .., b, .., c] => 0 }      // TwoRestPatterns
err  [first, ..rest] := &items                   // RefutableBinding: a slice may be empty
```

### 5.24 literals and strings [later]

- **Suffixes.** A numeric literal may end in a type name: `1u8`, `2.5f32`, `1_000_i64`. Without a suffix an integer literal takes the type the context expects, else `int`; a float literal takes the expected float type, else `f64`. An integer literal is never a float: `x f64 := 1` is `MismatchedTypes`, write `1.0`.
  `x := 1` is `int`, `x u8 := 1` is `u8`, and `1.5` is never an integer (`FloatToInt`). In hex the digits win: `0x1f32` is the number `0x1f32`; write `0x1f_f32` for the suffix.
  A value outside the type's range is `LiteralOutOfRange` (`300u8`, `-1u32`); `-128i8` is fine (the sign is part of the literal, 1.1). A suffix that is not a numeric type is `BadSuffix`.
- **Floats.** `1e9` is a float; `1.` and `.5` are not literals (`.5` would be a variant access); `1_000.5` is. `NaN` and the infinities are the constants `f64.NAN`, `f64.INF` (PRELUDE.md).
- **Escapes** in `"..."`, `'..'` and `b".."`: `\n \r \t \0 \\ \' \"`, `\xHH` (at most `\x7F` in a string or char, any byte in a byte string), `\u{1F600}` (1 to 6 hex digits, a Unicode scalar value). Any other `\c` is `UnknownEscape`; a lone surrogate is `BadUnicodeEscape`.
- **Strings** may span lines (the newline is part of the string; a trailing `\` skips it and the next line's leading whitespace, 1). Raw strings `r"C:\path"`, `r#"say "hi""#` have no escapes. An unclosed string is `UnterminatedString` and the lexer recovers at the next line that starts at column 0 or at `EndFile`.
- **C strings.** `CStr` is the owned C string and `&CStr` borrows one, as `str` and `&str` (3.3). Its unsized pointee `CStr..` is the one whose length is not stored: it ends at its NUL,
  so `&CStr` is **one pointer**, which C takes as a `char*`, and `.len()` on it counts up to the NUL as `strlen` does.
  `c"text"` is a `&'static CStr`: the bytes of the text followed by a NUL. Escapes are those of `"..."`; `cr"..."` is the raw form. A NUL inside (`c"a\0b"`) is `NulInCString`, because C would stop there.
  A C string literal **shares storage** with the string literal of the same text: the program holds `foo` once, and when any `c"foo"` exists that one copy gets a NUL after it.
  `"foo"` still has `len() == 3`; the NUL lies past its end and is never part of the `&str`. So `c"foo"` and `"foo"` point at the same first byte, and adding a `c""` never copies the text.
- **Text model.** `char` is one Unicode scalar value (4 bytes). `str` is UTF-8 and can only be sliced by byte range on character boundaries (`s[a..b]`, a panic off a boundary); `s.chars()`, `s.bytes()` and `s.graphemes()` (std.text) iterate; `s.len()` is bytes; there is no `s[i]`.

```
ok   mask := 0xFF_u8       big := 1_000_000u64      half := 0.5f32       path := r"C:\temp"       tab := "a\tb"
err  300u8                 // LiteralOutOfRange
err  x := 1.               // not a literal
err  "\q"                  // UnknownEscape
ok   name := c"sol"        greet := cr"C:\temp"     // `&'static CStr`, NUL added; "sol".len() stays 3
err  c"a\0b"               // NulInCString
```

### 5.25 closure capture and kinds [later]

- **Capture mode is inferred per variable**, as the weakest that works: a closure that only reads a variable borrows it (`&`), one that assigns or calls `&mut` methods borrows it mutably, one that moves it out (returns it, passes it by value, `drop`s it) takes ownership.
  An `AutoClone` value is borrowed like any other, as in Rust: only `move Fn` copies it (O179). After `f := Fn{=> x}`, `x = 2` while `f` lives is `BorrowConflict`, so a closure never reads a stale value. The closure's trait follows from that: no moves and no mutation is `Fn`, mutation is `FnMut`, a move out of a capture is `FnOnce` (it is also all three where the weaker bound is asked for, as in 3.2).
- **`move Fn{ .. }`** takes ownership of every captured variable, whatever it does with it. `move` is a contextual keyword, only directly before `Fn{`. It is how a closure outlives the function that made it: `makeCounter() impl FnMut() int { mut n := 0; move Fn{=> n += 1; n} }`.
- **Required bounds decide.** Where the expected type needs `'static` or `Send` (`thread.start`, `spawn.parallel`, a closure stored in a struct field of type `Fn() T`), a captured variable that would only be borrowed is moved automatically; if the local is used afterwards that is `UseAfterMove` at the closure, naming the variable. Inside a `task { }` scope `spawn` borrows (5.22).
- **Calling.** An `FnOnce` closure can be called once (`CalledTwice`); calling consumes it. A closure that captures nothing coerces to a function pointer of the same signature only at an annotated site and only if it is not `extern "C"` (5.21).
- Recursion needs a name: a closure cannot call itself; use a nested function (4.5).

### 5.26 method name clashes and coherence [later]

- **Resolution order** for `x.m(..)`: inherent methods first (`::` blocks of the type, 2.3), then trait methods from traits **in scope** (declared in or imported into this package; the implicit traits of 5.14 are always in scope). Receiver types are tried as `T`, `&T`, `&mut T`, then, for an array type (`[N]T`, `[]T`, `[dyn]T`, `[&]T`), the `[..]T` it holds, as `&[..]T` or `&mut [..]T` (O181), then through `Deref` (5.15).
- **Two traits** in scope with a method of the same name that both apply is `AmbiguousMethod` at the call. Choose with the path form: `Trait.m(x, args)` for a method, `Type.Trait.m(args)` for a function without receiver (`Shape.Default.make()`). An inherent method is called through its type the same way, `Point.read(&p)`, with the receiver written as the method takes it, and is a value without the call (`points.map(Point.read)`). The other way round, a function without receiver called on a value (`p.make()`), is `NotAMethod`. All are ordinary dotted paths: only the checker reads them. Import renames (`import a.Display as ADisplay`) also resolve it.
- **Coherence.** One implementation of a trait for a type per program: a second, or a blanket implementation that overlaps another, is `OverlappingImpl`, reported at the later one. The orphan rule (2.3) decides who may write an impl; there is no specialization (O59, except for the implicit impls below). Implicit impls (5.14) are not part of that test: for one trait and one type the order is **a named explicit impl, then one provided by another trait (2.9), then the implicit impl, then a blanket explicit impl**. A named impl (`Wrapper<int>::impl Clone{..}`) applies to exactly the types it names and wins over the implicit impl there, which still serves the other arguments (`Wrapper<str>`); a blanket impl never suppresses an implicit impl and loses to it, so a library's blanket cannot change a type that derives the trait. Named over provided and over implicit is the only place a narrower impl wins; two overlapping explicit impls stay `OverlappingImpl`.
- **A field and a method may share a name** (O180), as in Rust: `x.lines` is the field, `x.lines()` the method, `Entry.lines` the method as a value (types have no field paths). So a private
  field and its getter have one name. `x.f()` always calls a method: a field that holds a closure is called as `(x.f)()`, and `x.f()` where `f` is only a field is `FieldNotMethod`, with that fix.
  Adding a method later never changes what a call means.
- **The receiver must be known.** The checker goes in source order. `x.m(..)` where the type of `x` is still unresolved is `UntypedReceiver` (type annotations needed); there is no deferred lookup. An unsuffixed numeric literal counts as defaulted at the call (`a := 1` then `a.maximum()` is an `int`). The parameters of a closure take their types from the expected signature of the callee, which is resolved before its arguments are checked.

### 5.27 iterators are Rust-style [later]

Iterators work as in Rust and there is no generator syntax and no `yield`. An iterator is a type that implements `Iterator` (`type Item` and `next(&mut this) ?This.Item`); the adaptors (`map`, `filter`, `take`, `zip`, `chain`, `enumerate`, `collect`, ..) are lazy default methods of the trait (PRELUDE.md), and `for x in it` calls `intoIter` then `next` until `None`. A lazy sequence is written as an `Iterator` implementation, a generator expression `[for ..]` (5.7, collected eagerly), or one of the helpers in `std.iter`:

```
ok   fromFn(Fn{=> next()})               // `Fn() ?T`: stops at the first `None`
ok   successors(.Some(1), Fn{ .Some(it * 2) })      // 1, 2, 4, ...
ok   repeat(x), repeatWith(Fn{=> make()}), once(x), empty<T>(), zip(a, b), chain(a, b), unfold(state, Fn{s => step(s)})
```

`unfold(state, step)` calls `step(&mut state) ?T` until `None`. If a helper does not fit, write a struct and `impl Iterator` for it, exactly as in Rust.

### 5.28 futures and pinning [later]

Users never see `Pin`. The compiler turns an `async` body into a state machine that may borrow across `.await`; such a future is not moved after its first poll, and the runtime is the only caller of `poll`.
- `Future<T>` is a **sealed** trait in `std.task` (`SealedTrait` on a user `impl Future`): futures come from `async` functions and closures, from `sleep`, `timeout`, `race`, channel `recv` and the other `std.task` functions. Hand-written futures are not supported in the first edition; a callback API becomes a future through `std.task.oneshot<T>()`, whose sender completes the receiver.
- Self-referential structs are not expressible in safe code; the unsafe escape is `PtrMut` (5.31), without a `Pin` wrapper.
- A future value can be moved **before** it is awaited or handed to `spawn`/`race`/`timeout` (it has not started yet); the checker rejects moving a future that has been polled, which can only happen inside the runtime.

### 5.29 compile-time evaluation limits [later]

`const` evaluation (5.13) is deterministic and sandboxed: no I/O, no threads, no `unsafe`, no randomness, no clock.
- **Fuel.** A const evaluation has a budget of steps, default 10 000 000 per const item (`#![constFuel(n)]` at the top of a file changes it for that file; `[profile] constFuel` for the crate). Running out is `ConstFuelExhausted` at the item, naming the longest-running call chain. Recursion depth is limited to 256 (`ConstDepth`).
- A `panic` or a failed `assert` in a const is a compile error with the panic message (`ConstPanic`), at the use site of the const, with the const's own location as a note. `todo()` in const is `ConstPanic` too.
- Const code may allocate arrays and strings (type-computing code needs them); the result must be representable as static data: a `[dyn]T` or `str` result is stored as a fixed array/string in the binary, anything with a destructor that frees memory other than these is `NotStaticData` (types with `Static` are the exception, 5.19: they are created at startup).
- Results are cached per crate; changing no input changes nothing, so compile time of a const is paid once.

### 5.30 panics [later]

- A panic carries a `PanicInfo(message str, location Location, backtrace ?Backtrace)`. With `panic = "unwind"` (PROJECT.md) the stack unwinds, running `Drop` (5.16); with `"abort"` the process stops at once without drops and with exit status 134. A `main` that panics exits with status 101 after unwinding and printing `message` and `location` to standard error.
- **`std.panic.catch(f Fn() T) Res<T, PanicInfo>`** runs `f` and turns an unwinding panic into `Err`. It is the one place a panic can be stopped: use it at a boundary (a server loop, a test runner, `task`s do it for you, 5.22). With `abort` there is nothing to catch: `catch` just calls `f` (lint `CatchWithAbort`). The closure must be `UnwindSafe` (auto trait: not holding `&mut` to something outside, unless wrapped in `AssertUnwindSafe(f)`).
- **`std.panic.setHook(f Fn(&PanicInfo))`** replaces the default reporter; `takeHook()` returns the previous one. The hook runs before unwinding starts, on the panicking thread.
- A panic out of an `#[export("C")]` function (5.21) aborts instead of unwinding into C. A panic inside `Drop` while already unwinding aborts (`PanicInPanic`). A panic in a thread other than the main one ends that thread: `join()` is `Err(PanicInfo)`.
- `unreachable()`, `todo()`, `debugAssert`, `assert`, index out of range, integer overflow in debug, and division by zero all call `panic` (a variant chain never does, O130) and obey the profile.

### 5.31 raw pointers, layout and transmute [later]

`*T` is the owned heap pointer (O54). Unowned, unchecked pointers are the library types `Ptr<T>` (read) and `PtrMut<T>` (write) of `std.ptr` (re-exported by `std.ffi`); they are `AutoClone`, have no destructor and carry no lifetime.
- **Making** one is safe: the builtin casts `Ptr<u8>.(&str)` and `Ptr<u8>.(&[N]u8)` (address of the first byte; the length is `.len()`), `Ptr.from(&x)`, `PtrMut.from(&mut x)`, `p.cast<U>()`, `p.isNull()`, `Ptr.null()`, `p.addr() uint`, `p.add(n)` and `p.offset(n int)` (wrapping, no access). **Using** one is `unsafe`: `p.read()`, `p.write(v)`, the references below, `p.readVolatile()`, `p.writeVolatile(v)`, `p.copyTo(dst, n)`, `p.swap(q)`. `unsafe` is also required for `zeroed<T>()` (5.12), calling an `unsafe` function, and implementing an `unsafe trait`.
- **References from a pointer are anchored.** A pointer carries no lifetime, so a reference made from one takes its lifetime from an **anchor**: a reference to whatever keeps the memory alive (the owner, a handle, the buffer C writes into), passed as an argument. sol has no unbounded lifetimes (3.1), so there is no `asRef()` whose lifetime the caller picks.

  ```
  Ptr<T>::{
      unsafe asRefIn(this, anchor &'a O) &'a T                  // `O` is any type, also unsized (`str..`, `[..]u8`)
      unsafe sliceIn(this, len uint, anchor &'a O) [&'a]T
      unsafe asStatic(this) &'static T                          // memory that is never freed: static data, `getenv`
      unsafe sliceStatic(this, len uint) [&'static]T
  }
  PtrMut<T>::{
      unsafe asMutIn(this, anchor &'a mut O) &'a mut T          // the anchor is borrowed mutably for `'a`: no second `&mut` from it
      unsafe sliceMutIn(this, len uint, anchor &'a mut O) [&'a mut]T
  }
  ```

  - **What the borrow checker sees.** After the call the reference is an ordinary borrow of the anchor: using it after the anchor is moved or dropped, or returning it
    past the anchor's scope, is a borrow error like any other. The anchor is never read; it only lends its lifetime.
  - **What `unsafe` promises.** The memory is valid, aligned and initialized for `'a` (for the `Mut` forms, also not reached through anything else for `'a`). The anchor is
    the author's statement of *why* it lives that long, which the reader can check; picking the wrong anchor is the unsafe mistake, not one the compiler can find.
  - **`'static` by name.** `asStatic` and `sliceStatic` are the only way to a reference with no anchor, so a search for them finds every claim that memory lives forever.
    There is no `&'static mut` form.
  - `PtrMut<T>` also has the `Ptr<T>` forms (a shared reference from a writable pointer).

```
ok   Stmt::{ columnBytes(&this, col CInt) [&]u8 => unsafe { textOf(this.raw, col).sliceIn(lenOf(this.raw, col), this) } }   // `textOf`, `lenOf`: C calls; the result borrows `this`
ok   envValue(p Ptr<CChar>) &'static CChar => unsafe { p.asStatic() }                        // `p` from `getenv`: never freed
ok   x := unsafe { PtrMut.from(&mut buf).asMutIn(&mut buf) }    // `buf` stays mutably borrowed while `x` lives
err  leak(s Stmt) [&]u8 => unsafe { textOf(s.raw, 0).sliceIn(5, &s) }                      // borrow error: `s` is dropped at the end of `leak`
err  name(env &Env) &CChar => unsafe { getenv(c"USER").asRefIn() }                                   // missing argument: the anchor
err  first(p Ptr<int>) &'a int => unsafe { p.asRef() }      // SingleUseLifetime (3.1); there is no `asRef`, write `asRefIn(anchor)` or `asStatic()`
```
- **`std.mem.transmute<A, B>(a A) B`** reinterprets the bits; it is `unsafe`, and `A` and `B` must have the same size (`SizeMismatch`, checked at compile time for concrete types). `sizeOf<T>()`, `alignOf<T>()` and `offsetOf<T>(field)` are `const` functions.
- **Layout** is unspecified for a type unless marked: `#[repr("C")]` (declaration order, C padding), `#[repr(align(n))]`, `#[repr(packed)]` (no padding; taking `&` of a packed field is `UnalignedReference`), `#[repr("u8")]` and so on on an enum without an integer `as` type (the size of the compiler-chosen tag; with `as T` the tag is the value, 2.7). Enums are always tagged: there is no untagged union in the language, use `transmute` or `Ptr.cast` and `unsafe`.
- **Size.** A type that holds itself by value has no size (`InfiniteSize`: `struct A(next A)`, also through other types); a type that is larger than the target can address is `TypeTooLarge`.
- No inline assembly in the first edition. Atomics and fences are `std.sync.{Atomic, fence}` (5.20).
- Undefined behavior is: reading uninitialized or invalid values (`bool` other than 0 or 1, `char` outside the scalar range), a data race, an aliasing `&mut`, out-of-bounds or dangling access through a pointer. Safe code cannot cause it.

### 5.32 allocation and `core` [later]

- **Three library levels:** `core` (no heap, no OS: primitives, `?T`, `Res`, traits, `Atomic`, `Ptr`, formatting into a buffer), `alloc` (adds `*T`, `[dyn]T`, `str`, `Rc`, `Arc`, `Map`), `std` (adds I/O, threads, time, `async` runtime). `std` re-exports the others, so ordinary code writes `std`. The prelude (PRELUDE.md) is the part of `std` that is always imported; in a `core`-level crate it shrinks to what `core` has.
  A crate picks its level in `Sol.toml`: `[info] level = "std"` (default), `"alloc"` or `"core"`; naming a library above the level is `LevelExceeded`.
- **Allocator.** `trait Allocator { alloc(this, layout Layout) ?PtrMut<u8>; free(this, p PtrMut<u8>, layout Layout); realloc(..) }` has a default method set built on `alloc`/`free`. The global allocator is chosen once per program by marking a `const` of a `Static` type: `#[globalAllocator] const HEAP Bump := Bump.make(..)`; two of them is `DuplicateGlobalAllocator`, none means the system allocator at `std` level and `NoGlobalAllocator` at `alloc` level.
- **Out of memory.** `*T`, `[dyn]T`, `str` growth and `new(x)` call the OOM hook, which by default prints and aborts; `std.alloc.setOomHook(f Fn(Layout) never)` replaces it (`f` must not return: its return type is `never`). The fallible forms are `tryReserve(n) Res<none, AllocError>`, `tryPush(x) Res<none, AllocError>` and `tryNew(x) Res<*T, AllocError>`.
- A `core`-level crate has no `main` runtime: its entry is whatever the target defines (`#[export("C", name("_start"))]`), and `panic` goes to `#[panicHandler] handle(info &PanicInfo) never`, required exactly once (`NoPanicHandler`).

### 5.33 numeric semantics [later]

- **Sizes.** `int` and `uint` are pointer-sized (`pointerWidth`, PROJECT.md); `i128` and `u128` exist and are lowered by the backend where needed. Sizes and alignment of the primitives are what the target defines; `bool` is 1 byte, `char` is 4.
- **Integers.** Division and remainder by zero panic (`DivideByZero`, also in release; a constant divisor is checked at compile time: `ConstDivideByZero`), as does `MIN / -1` and `MIN % -1` (`Overflow`). `%` takes the sign of the dividend; `divEuclid` / `remEuclid` are the other pair. A shift by at least the bit width panics in debug and masks the amount in release (`ShiftOverflow`); `>>` is arithmetic for signed and logical for unsigned types.
- **Floats** are IEEE 754 binary32 and binary64, round-to-nearest-even, no fast-math. `NaN` is unequal to everything including itself and every ordered comparison with it is false (so `PartialEq` and `PartialOrd` only; `f64` is not `Eq`, `Ord` or `Hash`, 5.14). `-0.0 == 0.0`. Division by zero gives infinity or `NaN`, never a panic; `0.0 / 0.0` is `NaN`.
  `a.totalCmp(b) Ordering` is the total order (`-NaN < -inf < .. < -0 < +0 < .. < +inf < NaN`) for sorting; `f64.total(x)` wraps a float in `Total<f64>`, which is `Eq + Ord + Hash` and can key a `Map`.
- **Casts.** `i32.(x)` between integers is lossless only (5.15); `f64.(x)` from an integer is lossless only for `i8..i32`/`u8..u32` (and `f32` from `i8..i16`/`u8..u16`); every other float or float-to-integer conversion is `T.lossy(x)`: float to integer **saturates** and maps `NaN` to 0; integer to float rounds to nearest.
- **Formatting and parsing.** Float `Display` prints the shortest text that parses back to the same value (`0.1`, `1e21`, `NaN`, `inf`, `-0`); `{x:.2}` rounds half to even. `T.parse` rejects a leading `+` only for unsigned types and accepts `_` never (`ParseError`).
- **Constants** live on the type: `int.MAX`, `u8.MIN`, `f64.EPSILON`, `f64.NAN`, `f64.INF`, `f64.NEG_INF`, `f32.MAX`.

### 5.34 caller location [later]

- **`#[track]`** on a function makes its `Location` the **call site**: the compiler passes the location as a hidden argument. Inside, `here() Location` gives the call site (outside a `#[track]` function it is the location of the `here()` call itself); a `panic` from inside reports it as its `location`. If a `#[track]` function calls another, the location is handed down, so the report names the first caller that is not `#[track]`.
  The attribute is allowed on functions and methods (including trait methods; an impl inherits it), not on closures (`TrackOnClosure`). Taking a `#[track]` function as a value (O14) loses the tracking and reports the location of the call through the value.
- `Location(file &'static str, line uint, column uint)` is `Display` (`src/x.sol:12:5`), the file is relative to the crate root.
- The prelude's panicking helpers are all `#[track]`: `assert`, `assertEq`, `assertNe`, `debugAssert`, `unreachable`, `todo`, `panic`, `dbg` and index-out-of-range. (A variant chain never panics: a variant it does not handle is unwrapped or passed through, 5.8.)
- **`assert`** is an intrinsic: `assert(cond [, message impl Display])`. A failure prints `assertion failed: <the source text of cond>` (the text is copied by the compiler, trimmed and kept on one line) plus the message. `assertEq(a, b)` and `assertNe` print both values with `Debug` as `left` and `right`; they are `<L: PartialEq<R> + Debug, R: Debug = L>`, so `assertEq(s, "text")` compares a `str` with a `&str` (O180). A user function cannot capture argument text (the language has no macros); it can use `#[track]` and `here()`.

```
ok   #[track] check(ok bool) { if !ok { panic(f"bad state at {here()}") } }
ok   assert(x > 0, f"x was {x}")
err  Fn{ #[track] ... }                 // TrackOnClosure
```

### 5.35 `Any` and runtime types [later]

- **`trait Any`** is implemented automatically (like `Send`) by every type that has no borrowed data (everything `'static`). It makes `dyn Any`, `*dyn Any` and `&dyn Any` possible (5.18).
- On a `dyn Any`: `x.is<T>() bool`, `x.downcastRef<T>() ?&T`, `x.downcastMut<T>() ?&mut T`, and on an owned `*dyn Any` `x.downcast<T>() Res<*T, *dyn Any>` (the box is handed back on a mismatch). `typeId<T>() TypeId` (`Eq + Hash + Copy`, const) and `typeName<T>() &'static str` (const) are in `std.any`; `x.typeId()` works on any `dyn Any` value.
- `Error` has `Any` as a supertrait, so `dyn Error` can be inspected: `e.downcastRef<ParseError>()`.
- A type that borrows (`Page&`) is not `Any` (`NotStatic`). `typeName` is for humans, its text is not stable between compiler versions; `TypeId` is stable only within one build.

```
ok   items [dyn]*dyn Any := [dyn]*dyn Any.[new(1), new("two")]
ok   for it in &items { it.downcastRef<int>().Some{ println(*it) } }
```

### 5.36 struct update [core in 5.7, rules here]

`Type(a: 1, ..base)` (5.7) fills every field not listed from `base`, which must be an expression of the same type and is evaluated **after** the listed fields.
- **Moves.** Fields are taken from `base` the way a destructuring move does: a non-`AutoClone` field is moved out (a partial move: `base` can no longer be used as a whole, but its untouched fields still can), an `AutoClone` field is copied. `..base.copy` first copies the whole value when `base` has to stay usable; `..&base` is not accepted (`UpdateFromReference`).
- **Drop types** cannot be a base (`MoveOutOfDrop`), unless every unlisted field is `AutoClone`.
- **Visibility.** The expression names every private field implicitly, so it is allowed only where all fields are assignable (O70): in the declaring package, with `mut(crate)` on each field in its crate, or with `pub mut` on each field elsewhere (`PrivateFieldUpdate`).
- `..` alone and `..other` both stay as in 5.7; `..` fills from field defaults, `..expr` from the value. Only one of them, and it is last (`UpdateNotLast`).

### 5.37 labeled blocks [later]

`'name: { .. }` is a **block expression** that `break 'name value` leaves early with that value; without a break its tail expression is the value. The label rules of 5.17 apply (`ShadowedLabel`, `UnknownLabel`, no crossing closures).

```
labeled = LIFETIME ':' block                    // an expression; the statement form is the same token pair as a loop label

ok   found := 'search: {
         for row in grid { for cell in row { if cell.hit { break 'search Some(cell) } } }
         None                                   // not `.None`: an inferred variant cannot start a line (1.2)
     }
err  'a: { continue 'a }                        // LabelNotLoop: continue needs a loop label
err  'a: { break }                              // BreakOutsideLoop: an unlabeled break only targets a loop
```

All `break 'name value` and the tail must have one type (`never` fits anywhere); a labeled block with a type other than `none` needs a value on every path. `return` still leaves the function. Loops and blocks share the namespace of labels.

### 5.38 default parameters [core in 2.2, rules here]

A parameter `name Type = expr` (2.2) is optional.
- The default is evaluated **at each call that omits it**, in the scope where the function is **defined** (it can use items and other parameters declared **before** it, never the caller's locals), so `grow(v [dyn]int, extra [dyn]int = [dyn]int.())` gets a fresh array each time. It must have the parameter's type.
  In a method it may read `this`, which is declared before every parameter. It cannot leave the function: `return`, `break`, `continue` and postfix `?` in a default are `JumpInDefault`.
- **A default decides the type** of an `impl Trait` parameter that a call leaves out: with `println(value impl Display = "")`, the call `println()` is one with a `&str`.
  The written arguments are evaluated first, in the order they are written, then the omitted defaults in declaration order; the fields that `..` fills in a struct literal (5.7) follow the listed ones the same way.
- **Passing.** Omitted from the right as usual (`greet(name)`), or skipped by naming later ones: `connect(host, port: 80, timeout: 5.sec())`. After the first named argument all later arguments are named (5.2). A skipped parameter that has no default is `MissingArgument`.
- **Traits and impls.** A trait method may give defaults; an impl may not repeat or change them (`DefaultInImpl`), callers through `dyn Trait` see the trait's. The generic parameter can appear in a default: `make<T>(x T = T.()) ..`.
- **As a value.** A function with defaults used as a value (`list.map(grow)`) has the type with **all** parameters; defaults are not part of a function's type (`MissingArgument` when called through the value). Struct literals (`Type(a: 1, ..)`, 5.7) take defaults from the field declaration defaults (2.6), not from this rule.

### 5.39 atomic orderings and the memory model [later]

- **`Order`** (`std.sync`): `.Relaxed .Acquire .Release .AcqRel .SeqCst`. Every `Atomic<T>` method takes it as a defaulted last parameter (5.38), and the default is **`.SeqCst`**, so code that never names an order is correct and slow-ish: `n.load()`, `n.store(v)`, `n.fetchAdd(1, .Relaxed)`, `n.swap(v)`, `n.compareExchange(current, new)` (`Res<T, T>`: the old value either way), `n.compareExchange(current, new, success: .AcqRel, failure: .Acquire)`, `n.fetchUpdate(Fn{old => ..})`, `fence(.SeqCst)`.
  `Atomic` works on `bool`, the integers, `uint`/`int` and `Ptr<T>`; other `AutoClone` types go through `Mutex`.
- **Invalid combinations** are `InvalidOrdering` at compile time when the orders are constants (`load` with `.Release` or `.AcqRel`, `store` with `.Acquire` or `.AcqRel`, a `failure` order stronger than `success` or `.Release`/`.AcqRel`), a panic otherwise.
- **Model.** The C++20 model: operations on one location are totally ordered, `Release` pairs with `Acquire`, `SeqCst` operations are in one global order. Thread start and `join`, `Mutex` unlock/lock, channel send/receive, `Once`, and a task's `spawn`/`await` are synchronizing. A **data race** (two unsynchronized accesses, one a write, to non-atomic memory) cannot happen in safe code and is undefined behavior in `unsafe` (5.31).

### 5.40 thread-local storage [later]

`std.thread.ThreadLocal<T>` is a `Static` type (5.19) usable in a `const`, and it is `Sync` even when `T` is not `Send`/`Sync`: each thread sees its own `T`.
```
const DEPTH ThreadLocal<Cell<int>> := ThreadLocal.make(Fn{=> Cell.(0)})

enter() { DEPTH.with(Fn{c => c.set(c.get() + 1)}) }
```
- `make(init Fn() T)` takes a capture-free closure; the value is created **lazily** on the first access of each thread. `with(f Fn(&T) R) R` runs `f` on the thread's value; `R` cannot borrow from the `&T` (`LocalEscapes`). For a `Cell` or `RefCell`: `t.get()`, `t.set(v)`, `t.take()`, `t.replace(v)`.
- Destructors of a thread's values run when that thread ends, in unspecified order; the main thread's values are not destroyed when the process exits (like a `const` `Static`), and `std.process.exit` runs none.
- **Async.** A task may resume on another thread after an `.await`, so a `ThreadLocal` must not be read across one: `with` takes a synchronous closure, and holding a `&T` obtained from it across an `.await` is `LocalAcrossAwait`. Use task-local state (a channel or `Arc<Mutex<..>>`) instead.
- Access after the thread's local values were destroyed (from another thread-local's destructor) is `Err(AccessError)` from `tryWith`; `with` panics.

### 5.41 higher-ranked bounds [later]

There is no `for<'a>` syntax. Instead, a lifetime that appears in an `Fn(..)` / `FnMut(..)` / `FnOnce(..)` bound and **nowhere else** in the signature or head is **universally quantified** for that bound: `F: Fn(&'a T) &'a U` means "for every `'a`, `F` maps a `&'a T` to a `&'a U`". A lifetime the signature also uses outside the bound (a parameter, the return type, the head) belongs to the function and is fixed: `apply<F: Fn(&'a T) &'a U>(f F, x &'a T) &'a U`.
- Elided lifetimes in an `Fn(&T) &U` bound follow the usual elision rules (3.1) *inside the bound*: with a single reference input, the output borrows from it.
- The common case `F: Fn(&T) &U` needs nothing written. A lifetime used once is `SingleUseLifetime` here too: `F: Fn(&'a T) bool` is `F: Fn(&T) bool`.

```
ok   mapRef<T, U, F: Fn(&'a T) &'a U>(items [&]T, f F) [dyn]&U => [for i in items => f(i)]
ok   firstWhere<T>(items [&'a]T, pred impl Fn(&T) bool) ?&'a T
ok   apply<F: Fn(&'a T) &'a U>(f F, x &'a T) &'a U => f(x)    // `'a` is also a parameter's: the function's, not quantified
err  holder(x &'a int) int => 0         // SingleUseLifetime: write `x &int`
```

### 5.42 `dbg` [later]

`dbg(value)` (prelude, `#[track]`) prints `[src/x.sol:12:5] expr = value` to standard error, using `Debug` with `#?` pretty form, and **returns the value** (moved), so it can wrap any expression: `total := dbg(a + b) * 2`. The `expr` text is copied by the compiler like `assert`'s (5.34). `dbg()` prints only the location. Several arguments, `dbg(a, b)`, return a tuple.
It works in every profile; a release build with `dbg` still in the code gives the lint `LeftoverDbg` (an error under `--deny warnings`).

### 5.43 path roots in expressions, types and patterns [core]

A name can be written as a full path without an `import`: `crate.shapes.area(s)`, `extern.serde.parse(text)`, `x crate.shapes.Vec2`, `crate.ledger.Item.Kilo` (as an expression, in a type position, and as the path of a pattern, a struct literal or an attribute argument).

```
path_root   = 'crate' | 'extern'
```

- **Two roots, no more.** `crate.` starts at the root of the current crate, `extern.name.` at the dependency `name` of `Sol.toml` (`UnknownCrate` when it is not listed). Both words are already keywords (`extern` also starts an FFI block or a C function type, 5.21): the parser picks by the next token, `.` means path root, a STRING means the FFI forms, so no new keyword and no lookahead beyond one token.
- **`crate.this`** is the **current package** (the package of the file the path is written in; `this` is a keyword, so no package can be called that, and the form is never ambiguous). It is a root of its own: `crate.this.helper()`, `crate.this.net.connect()` (the child package `net` of the current one), `x crate.this.Config`. It is valid only directly after `crate` (`crate.a.this` is `ThisNotFirst`) and has nothing to do with the receiver `this` of a method (`this.x` stays the field).
  Items of the current package are visible by their bare name anyway, so `crate.this.` is for **child packages** (the expression form of the import root `.net`, which stays) and for spelling a name out where a local would capture the bare one.
- **No other relative roots.** There is no `super` (the parent package is reached by the full `crate.` path or an `import`), and a leading `.` stays the inferred variant (`.Some(1)`). A path that is long can be shortened once with `import crate.work.queue`, then `queue.push(x)`.
- **A bare identifier is never a package.** `net.connect()` is a local, parameter, import binding or item, by the usual lookup (4.1); if that finds nothing it is `UnknownName`, not a package lookup. **A local wins:** an import binding that a local would shadow is already `ShadowedName` (no-shadowing, 4.1), and a path is only ever read through its root, so no local can capture `crate.net.connect()`.
- **Walking the path.** After the root the checker takes consecutive **package** names (one per folder), then one **item** (`UnknownPackage` / `UnknownItem` when a segment matches neither), then the usual member rules: associated functions, variants, fields and methods (`crate.shapes.Shape.Circle(1)`, `crate.a.Vec2.make(1, 2)`). The item segment decides where the package part ends, which is unambiguous because of the next rule.
- **`PackageItemClash`.** Inside one package a child package (a folder) and an item (function, constant, type, import binding) may not have the same name. The fault is reported at the later of the two (the item if the folder exists first). This is what makes `crate.net.connect` unambiguous: a segment is either a package or an item, never both.
- **Privacy still applies.** A path does not bypass visibility: `crate.a.hidden()` is `PrivateItem` when `hidden` is not visible from the caller (2.6), exactly as if it had been imported.
- The root alone is not a value: `x := crate` or `f(extern)` is `PathNotValue`.

```
ok   total := crate.shapes.area(s) + extern.mathx.sqrt(2.0)
ok   conn := crate.this.net.connect(addr)           // child package `net` of the current package
ok   (v crate.shapes.Vec2) := crate.shapes.Vec2.make(1.0, 2.0)
ok   match tok { crate.lex.Token.Symbol(s) => s, _ => ' ' }
ok   if r is extern.serde.Error.Eof { }
err  net.connect()                  // UnknownName: a bare name is never a package
err  super.queue.push(x)            // `super` is not a keyword here: UnknownName
err  crate.a.this.f()               // ThisNotFirst: `this` only follows `crate` directly
err  extern.nothere.f()             // UnknownCrate
err  x := crate                     // PathNotValue
err  net() { }                      // PackageItemClash, reported here when this package also has a folder `net` (5.43)
```

### 5.44 Rust crates [later]

A Rust crate is used like a sol crate: it is listed in `Sol.toml` and imported by its dependency name. There is **no `extern "Rust"` block** and no hand-written binding; the build generates both sides
of a bridge from the crate's public API. Rust has no stable binary interface (calling convention, layout of `Vec`/`String`/enums, mangled names and uninstantiated generics all change or do not exist),
so every call crosses through the C interface of 5.21, while sol type-checks and **borrow-checks the real Rust signature**: lifetimes, `&`/`&mut`, `Send`/`Sync` and `unsafe` carry over, so most calls
need no `unsafe`.

```
[dependencies]
regex = { rust = "1.10" }                       # also { rust = { path = "../shim" } } or { rust = { git = "..", rev = ".." } }; `features = [..]` are the Rust crate's features
```

```
ok   import regex.{Regex}
ok   re := Regex.make(r"\d+").Ok{it}.Err{panic}         // Rust `Regex::new` -> `Regex.make`
ok   found := re.isMatch("a1")                           // `is_match(&self, haystack: &str) -> bool`
ok   n := extern.regex.Regex.make("x")                   // full path (5.43) works as for any crate
```

**How the bridge is built.** For each Rust dependency the build reads the public API (rustdoc's JSON output: items, signatures, lifetimes, bounds), then generates

1. a Rust **shim crate** with one `#[no_mangle] extern "C"` wrapper per function, method and generic instantiation that sol code uses, built with cargo and linked like a `#[link]` library (the MIR interpreter loads it as a shared library and calls it through its host-function table);
2. the **sol declarations** for that API, overlaid like build-script output (PROJECT.md 5), so the checker sees ordinary items with sol types. They are not written by hand and not visible as source.

Only what the sol code uses is wrapped, so a large crate costs little. A Rust item the bridge cannot map is left out of the generated API; using it is `UnmappedRustItem`, naming the reason.

**Types.** The mapping follows the type table of 3.3:

| Rust | sol | crossing |
|---|---|---|
| `bool`, `char`, `i8`..`i128`, `u8`..`u128`, `f32`, `f64`, `usize`, `isize`, `()`, `!` | same names, `uint`, `int`, `none`, `never` | by value |
| `&'a T`, `&'a mut T`, `&'a [T]`, `&'a str` | `&'a T`, `&'a mut T`, `[&'a]T`, `&'a str` | pointer (and length) |
| a type with exactly one lifetime parameter, `Lexer<'a>`, `Iter<'a, T>` | a view type, `Lexer&'a`, `Iter<T>&'a` (3.1) | as the type itself |
| a type or trait with several lifetime parameters, `Pair<'a, 'b>`; a trait with one, `Visitor<'de>` | named lifetimes, `Pair&['a, 'b]`, `Visitor&'de` | as the type itself |
| `Option<T>`, `Result<T, E>` | `?T`, `Res<T, E>` | converted by the shim; `Option<&T>` and `Option<Box<T>>` keep the null niche |
| `Box<T>`, `Box<[T]>`, `Box<str>`, `Vec<T>` | `*T`, `[]T`, `str`, `[dyn]T` | ownership handed over as pointer, length and capacity, rebuilt on the other side |
| `String` | `str` (the shim calls `into_boxed_str`) | a parameter of type `String` takes a `StringBuilder` |
| `Rc<T>`, `Arc<T>` | `Rc<T>`, `Arc<T>` | handed over as the raw pointer |
| a struct or enum with private fields or no `#[repr(C)]` | an **opaque** type with the same name | sol holds it behind `*T` or by value with the size the shim reports; fields are not visible, methods are |
| a `#[repr(C)]` struct with public fields | a sol struct with the same fields and `#[repr("C")]` | by value |
| a fieldless enum | `enum` with `as` its repr type (2.7) | by value |

- **Allocator.** Owned values can only cross when both sides free memory with the same allocator. A program that links a Rust crate uses Rust's global allocator for sol as well; a `#[globalAllocator]` (5.32) is then also registered as Rust's `#[global_allocator]` by the shim.
- **Drop and copy.** Dropping a Rust value in sol calls its `Drop` through the shim; `.copy` calls `Clone` (a Rust type without `Clone` has no `.copy`, a `Copy` type is `AutoClone`).
- **Names.** Rust names are mapped by one fixed rule: `snake_case` functions, methods and fields become `camelCase` (`is_match` -> `isMatch`), `new` becomes `make` (O33), and a name that is still a sol keyword gets a trailing `_` (`type` -> `type_`, `match` -> `match_`). Types keep their names; `SCREAMING_SNAKE` constants stay. A clash after mapping is `RustNameClash`; the `Sol.toml` entry may rename items: `rename = { "Regex::new_with" = "makeWith" }`.
- **Generics.** A generic Rust function or type is instantiated by the bridge **for each set of type arguments sol uses**, so `Vec<u8>` or `HashMap<String, u32>` work. Type arguments must be Rust types or primitives in the first version; a sol type as a type argument (`Vec<MySolStruct>`) needs a Rust mirror type and is `SolTypeInRustGeneric` until that exists.
- **Traits.** Rust traits appear as sol traits; calling their methods on Rust types goes through the shim. A **sol type implementing a Rust trait** (an `Iterator`, `std::io::Read`, a callback trait) is done by a generated Rust adapter that holds a sol vtable; sol closures passed as `impl Fn(..)` use the same adapter. Both arrive after plain calls work.
- **Panics.** Every shim call is wrapped in `catch_unwind`: a Rust panic becomes a sol panic with the same message and the location of the sol call (5.30). A sol panic inside a sol closure called from Rust is caught in the adapter and resumed on the sol side; unwinding never crosses the boundary.
- **Not available.** Rust macros (`println!`, `vec!`), proc-macro derives on sol types (sol's implicit traits and empty impls replace them, 5.14), `Pin`, `async fn` and futures (two runtimes would have to cooperate), and `const fn` in sol `const` code (5.29: the shim is not available at compile time).
- **Faults:** `UnmappedRustItem`, `RustNameClash`, `SolTypeInRustGeneric`, `RustBuildFailed` (cargo or rustdoc failed; their output is shown), `RustToolchainMissing`.

```
err  extern "Rust" ( f() )                          // UnknownAbi: Rust crates come from Sol.toml, never from a block
err  re.as_str()                                     // UnknownName: the mapped name is `asStr`
err  m := indexmap.IndexMap<int, MyStruct>.make()     // SolTypeInRustGeneric: `MyStruct` is a sol type
```

## 6. Disambiguation rules (the parser has to be deterministic here)

Statements that begin with an identifier are the hard part. The parser **never backtracks**; it uses these rules:

0. **Leading `#[..]`** attributes are collected first and attached to whatever follows; the rules below see the thing after them.
1. **Keyword start** (`if for match return break continue import pub mut const unsafe struct enum trait type extern task spawn`): the keyword decides.
   A `LIFETIME` followed by `:` at the start of a statement or an expression labels what follows: `'a: for` a loop (5.17), `'a: {` a block (5.37); `break` and `continue` may be followed by a `LIFETIME` (the lexer never produces one in expression position otherwise).
   `const` followed by `if`, `for`, `match` or `{` starts a compile-time statement (5.13); `const` followed by anything else is the declaration modifier (`const MAX := 1`, `const f() ..`).
2. **`IDENT <type-start>`** where `<type-start>` is an IDENT, a primitive, `crate`, `extern`, `&`, `*`, `?`, `impl`, `dyn`, or `[` followed by a type-like token (`..` included):
   scan the type at token level (balanced brackets, no parsing) and look at the token after it. Only `:=` makes it a typed declare `a int := 1`;
   anything else is an expression, so `list[0] = 1`, `a & b` and `value?` are not declarations.
3. **`IDENT ':='`**: declare.
4. **`type '::' ...`** (a type followed by `::`; generics that touch the name are scanned as in 5b): method definition or method block (2.3). In a body only a block or an impl: `::` followed by `{`, `where`, `impl` or `unsafe`; `::` and a name is `RustSpelling` (4.5, 7.1).
5. **`IDENT '(' ... ')'`**: scan to the matching `)` (token level, balanced, no parsing). Look at the token after it:
   - `:=` : if the IDENT starts with a **lowercase** letter, a declare with a tuple type (`var (int, int) := ...`); if it starts with an **uppercase** letter
     it is a declare whose pattern starts with a type or variant name: `Run(result:, ..) := run()`. The parser accepts the full pattern grammar here, because it cannot tell
     a struct from a variant (`Wrapper(x)` and `Some(x)` look alike); the checker rejects a positional field on a struct (`Wrapper(x) := w` is `PositionalStructPattern`, there are
     no tuple structs) and a variant pattern (`Some(x) := opt` is `RefutableBinding`), O146. An uppercase path (`crate.a.Run(..) :=`) is scanned the same way.
   - `{` or `=>` or `where` or a type-start (and then `{`/`=>`): **function definition**
   - anything else (terminator, operator, `.`, `)`...): **call expression**
5b. **`IDENT '<'` that touches** (a generic function definition or a generic call): scan to the balanced `>`; the scan alphabet is the type-like tokens of 5.2 **plus**
   `:` `+` `=` `const` (definition-only tokens). If the `>` touches a `(`, scan to that call's matching `)` and then apply the follow-token test of rule 5:
   `{` / `=>` / `where` / type-start means **generic function definition** (`f<P: Tr&'a>(x P) &'a T { .. }`), anything else means **generic call** (and the scan must then
   have used only the expression alphabet, otherwise it is a fault).
6. **Statement starting with `(`**: scan to the matching `)`. If `:=` follows it is a destructuring declare `(a, mut b) := (1, 2)` or `(id:, name: n) := ..`; otherwise an expression (tuple, named tuple, grouping, or none value).
7. **Statement starting with `{`**: always a block (no literal uses braces, 5.7).
8. Otherwise parse an expression; if an assign operator follows, it is an assignment and the expression must be a place.

In `cond` position (`if`, `for`, `match`) `'.' IDENT '{'` / `'->' IDENT '{'` is **not** a variant access block (5.4); the `{` is the block of the `if`/`for`/`match`.

```
ok   add(a int, b int) int { a + b }      // rule 5: function
ok   add(1, 2)                            // rule 5: call
ok   var (int, int) := (1, 2)            // rule 5: tuple-typed declare
ok   Wrapper(x:) := w                    // rule 5: struct destructure
err  Wrapper(x) := w                     // rule 5: struct fields are named, write `Wrapper(x:) := w`
ok   f<P: Tr&'a>(x P) &'a T => x           // rule 5b: generic definition
ok   f<int>(1)                             // rule 5b: generic call
ok   (a, b) := (1, 2)                      // rule 6
ok   (id:, name: n) := (id: 1, name: "a")  // rule 6
ok   Run(result:, ..) := run()             // rule 5
ok   (1, 2)                               // rule 6: tuple expression statement
ok   (a: 1)                                // rule 6: named tuple expression
ok   { a := 1 }                            // rule 7: block
ok   if x { y := 1 }                      // a `{` after a condition is its block
```

### 5.45 moves, borrows and lifetimes: the faults [later]

The rules are Rust's: a value has one owner, a borrow ends at its last use (not at the end of its scope), and `x.push(x.len())` works (two-phase borrows).

| fault | when |
|---|---|
| `UseAfterMove` | a value is used after it was moved, on any path |
| `MoveOutOfBorrow`, `MoveOutOfDrop` | a move out of something borrowed, or out of a part of a `Drop` type (5.16) |
| `BorrowConflict` | a use at odds with a live borrow, or a write to what is borrowed |
| `MoveWhileBorrowed` | a move of what is borrowed |
| `BorrowOutlivesValue` | a reference is kept longer than what it refers to: a returned reference to a local, a local where `'static` is asked |
| `LifetimeMismatch` | a relation between lifetimes that the signature does not state: returning, or storing behind a `&mut`, what may not live long enough; `T: 'a` |

### 5.46 type faults that belong to no one section [core]

| fault | when |
|---|---|
| `MismatchedTypes` | a value of another type than the place, parameter, result or branch wants; a condition that is not `bool` |
| `NoCast` | a cast that is defined in no direction and has no `tryFrom` either, such as between `char` and a float (5.15, O179) |
| `CannotInfer` | a type or type argument that nothing decides (`x := None`): write it |
| `TypeArgumentCount` | too many or too few type arguments |
| `BoundNotMet` | a type that does not implement a bound of the parameter it stands for, a supertrait of a trait it implements, or the trait of the object it should become |
| `UnexpectedArgument`, `UnknownArgument`, `DuplicateArgument` | more positional arguments than parameters; a name that is no parameter; a parameter or field given twice. A missing one is `MissingArgument` |
| `MissingTraitMethod`, `MissingTraitItem` | an impl without a required method or constant; without an associated type |
| `UnknownTraitItem`, `TraitItemMismatch` | an impl with something the trait does not have, or declared unlike in the trait |
| `MissingPatternField` | a pattern that leaves fields out without `..`; a field that is not there is `UnknownItem` |
| `AssignToImmutable` | a change of what is not `mut` (4.2) |
| `NonLocalImpl` | a method block or impl in a body for a type that is not declared in the same block (4.5) |
| `GenericMemberType` | a member type with type parameters of its own (2.11) |
| `MisplacedMemberType` | a member type outside the block attached to its owner's declaration, or inside another member type (2.11) |
| `UnsafeCall` | a call of an `unsafe` function outside `unsafe` (5.12) |
| `UnsafeCast` | a cast that needs `unsafe` outside it: into a `distinct` type on a reference, or out of one on a `&mut` (2.10) |
| `NotAMethod` | a function without receiver called on a value (5.26) |
| `ForeignInherent` | a method block with generics in front (`<T> [..]T::{..}`) outside `std` (2.3) |
| `BlanketInherent` | a method block headed by a bare parameter (`<T> T::{..}`); only an impl may be (2.3) |
| `FieldNotMethod` | `x.f()` where `f` is a field and not a method: call a closure in a field as `(x.f)()` (5.26) |
| `ViewNotOwner` | a view (`&mut str..`, `[&mut]T`) where a reference to the owner is needed: passed as a `&mut str` or `&mut []T`, or `*view = value`, which would replace the value (3.3) |
| `UseMapForm` | `.Some{..}` or `.Ok{..}` whose block does not fit what the chain gives: a map, write `->Some{..}` (5.8) |
| `NotConst` | `const` code that calls a function that is not `const` (5.13) |
| `PatternInConst` | a pattern instead of a name in a package constant (2.5) |
| `ComputedTypeInSignature` | a type computed by `const` code outside a body (5.13) |
| `JumpInDefault` | `return`, `break`, `continue` or `?` in a parameter default (5.38) |
| `OrPatternMismatch` | alternatives of an or-pattern that do not bind the same names, types and `mut` (5.6) |
| `SeparateImports` | (warning) several imports in a row that could be one `import ( .. )` (2.1) |
| `RedundantReturn` | (warning) a `return` as the last statement of a body (4.3) |
| `RedundantVisibility` | (warning) a field visibility that its `mut` already gives: `pub(crate) mut(crate)`, or `mut` on a field without `pub` (2.6) |
| `LongForm` | (warning) a long form that has a shorthand: `f(name: name)`, `Ok(())`, `f() T => { .. }` (5.1) |
| `UnknownItem`, `PrivateItem` | a field or method that does not exist; one that may not be seen from here |
| `TypeCycle` | an alias that names itself (2.10) |
| `TraitCycle` | traits that are each other's supertrait, also through a provided impl (2.9) |

---

## 7. Error recovery contract

- The parser never panics and never loops without consuming a token. Every not-yet-supported construct is a fault, not `todo!()`.
- A fault is recorded once; the parser then **synchronises** to the next terminator at brace depth 0, or the closing `}` of the current block, **without consuming the next statement's first token**.
- A fault in one statement must not hide faults in later statements, and must not change how later valid statements parse.

```
err  a := 1 2            // 1 fault; the next line still parses
     b := 3
err  f(1,                // unclosed: 1 fault, ends at the block / file end
```

### 7.1 Rust spellings

Code written from Rust habit, by a person or an AI agent, is the most common wrong input sol will see. Every Rust spelling the table
below lists is a **hard fault** (`RustSpelling`) whose message gives the sol spelling. Then the parser **parses the construct as if it were written in sol**,
so the faults after it are still reported (the contract above).

- **Reserved words.** `fn let loop while self Self use mod` are keywords that sol never uses. They exist so that a Rust spelling is always recognised,
  never mistaken for a name: `let` as a variable, `use` as a function or `mod` as a field is `ReservedKeyword`. `impl ... for` needs no new word: the fault fires on `impl` followed by a path and `for`.
- **Two kinds of fix.** Each entry is **safe** (a pure syntax rewrite with the same meaning) or **suggested** (a guess, or a change in meaning). `sol fix` rewrites the source
  with the safe fixes; `sol fix --suggested` applies the suggested ones too. `sol check --json` lists both, with the kind, for an agent or an editor.
- **Never a rename.** `sol fix` never renames a definition. A snake_case function, method or value name breaks O15 only as the lint `RustStyleName`, which has no fix.
  Rewriting a *use* to an existing camelCase method (`.is_empty()` to `.isEmpty()`) is not a rename: it only fires when the snake_case name does not exist and the camelCase one does.
- **Two levels.** The parser catches spellings by their shape (first table). Names are caught at **lookup**, only when a name does not resolve (second table): the fault there stays
  `UnknownName` / `UnknownItem` and carries the same fix data, so nothing changes for code that defines its own `Vec` or `unwrap`. At lookup the type is known, so some fixes that would be guesses in the parser are safe.
- **One table.** Both tables are data in the compiler, read by the parser, resolve and `sol explain RustSpelling`, and they are the Rust-to-sol page of the agent reference (section 9, open list).
  A new entry is added when a Rust spelling turns up that the tables miss.

Recognised by shape (parser):

| Rust | sol | fix |
|------|-----|-----|
| `fn name(..)`, `pub fn`, `const fn`, `async fn` | `name(..)`, `pub name`, `const name`, `async name` | safe |
| `let x = e`, `let mut x = e`, `let x: T = e` | `x := e`, `mut x := e`, `x T := e` | safe |
| `let P = e else { .. }` | `v := e.None{ .. }` or a variant chain (5.8) | suggested |
| `a: T` in a parameter list, `-> T` after it | `a T`, `T` | safe |
| `self`, `&self`, `&mut self`, `Self` | `this`, `&this`, `&mut this`, `This` | safe |
| `type A = B`, `const N: T = e` | `type A := B`, `const N T := e` | safe |
| `use a::b::{c, d};` | `import a.b.{c, d}` | safe |
| `mod name;` | nothing: a folder is a package (2) | suggested (deletes the line) |
| `impl X { .. }`, `impl Trait for X { .. }`, `impl<T> Trait for X<T>` | `X::{ .. }`, `X::impl Trait { .. }`, `X<T>::impl Trait` | safe |
| `struct X { a: T }`, `struct X(T);`, literal `X { a: 1 }` | `struct X(a T)`, a named field, `X(a: 1)` | safe; the tuple struct is suggested (a field name is needed) |
| `enum E { A, B(T) }` | `enum E(A, B(T))` | safe |
| `while c { }`, `loop { }`, `while let P = e { }` | `for c { }`, `for { }`, `for e is P { }` | safe |
| `if let P = e { }` | `if e is P { }` | safe |
| `\|x\| e`, `\|a, b\| { .. }`, `\|\| e`, `move \|x\| e` | `Fn{x => e}`, `Fn{a, b => ..}`, `Fn{=> e}`, `move Fn{x => e}` | safe |
| `X::name(..)`, `X::CONST` in an expression | `X.name(..)`, `X.CONST` | safe |
| `f::<T>(..)` | `f<T>(..)` | safe |
| `e as T` | `T.lossy(e)` (Rust's `as` meaning); prefer `T.(e)` or `T.tryFrom(e)` when the value always fits | suggested: the meaning question is the user's |
| `<'a>` in generics | lifetimes after `&` (3.1), `LifetimeInGenerics` | safe in a function (delete it), suggested in a type |
| `&[T]`, `[T; N]`, `()`, `!` as types | `[&]T`, `[N]T`, `none`, `never` | safe |
| `name!(..)` | sol has no macros: `println!` → `println`, `assert_eq!` → `assertEq`, `format!("{}", x)` → `f"{x}"`, `vec![..]` → `[dyn]T.[..]` | suggested |
| `#[derive(..)]` | nothing for the implicit traits (5.14), an empty impl for the others: `Point::impl(PartialOrd, Serialize) {}` | suggested |
| `;` at the end of a line | nothing (`MisplacedSemicolon`, 1.2) | safe |

Recognised at lookup (only when the name does not resolve):

| Rust | sol | fix |
|------|-----|-----|
| `Vec<T>`, `Option<T>`, `Result<T, E>`, `Box<T>` | `[dyn]T`, `?T`, `Res<T, E>`, `*T` | safe |
| `usize`, `isize` | `uint`, `int` | safe |
| `String` | `str` (owned text) or `StringBuilder` (text being built) | suggested |
| `X::new(..)` / `X.new(..)` | `X.make(..)` (O33), `[dyn]T.()` for a `Vec` | suggested |
| `.unwrap()`, `.expect("m")` | `.Err{panic}` on a `Res`, `.None{ panic("m") }` on an `?T` | safe (the type is known) |
| `.to_string()` | `f"{x}"` or `.copy` on a `&str` | suggested |
| a snake_case method that does not exist (`.is_empty()`, `.push_str(s)`) | its camelCase twin when one exists (`.isEmpty()`); a method sol names differently, from the table (`.push_str(s)` → `.push(s)`) | safe for a plain case change, suggested for a different name |

```
err  fn add(a: i32, b: i32) -> i32 { a + b }      // RustSpelling ×3 (safe): add(a i32, b i32) i32 { a + b }
err  let mut total = 0                            // RustSpelling (safe): mut total := 0
err  xs.iter().map(|x| x * 2)                     // RustSpelling (safe): xs.iter().map(Fn{x => x * 2})
err  n := len as u8                               // RustSpelling (suggested): u8.lossy(len), or u8.(len) / u8.tryFrom(len)
err  names Vec<str> := Vec::new()                 // UnknownName + fix (safe): [dyn]str; RustSpelling `::` (safe) then `new` (suggested): [dyn]str.()
err  let := 1                                     // ReservedKeyword: `let` is reserved for the Rust-spelling hint
ok   parse_line(s &str) Res<Line, ParseError> { .. }          // RustStyleName (lint): compiles; never renamed by `sol fix`
```

---

## 8. Single source of truth

| Fact | Lives in |
|------|----------|
| tokens, keywords, symbols, primitive types, `nl_before` | `tokenizer/src/token/*` and the lexer |
| how the parser consumes tokens (lazy buffer, lookahead, recovery) | `PARSER_DESIGN.md` |
| binary operator spelling, precedence, associativity | **one** table in `ast` (`BinaryOperatorKind`); the parser reads it, never keeps its own enum |
| unary operator spelling | one table in `ast` |
| this grammar | this file; the tests under `parser/src/**/tests` quote the `ok`/`err` examples |
| Rust spellings and their fixes (safe / suggested) | the two tables of 7.1, kept as data in the compiler: parser, resolve and `sol explain` read them |
| the prelude: names, traits and methods every file sees | `PRELUDE.md` (draft) |
| which trait method each operator calls | `#[operator("..")]` in the prelude source (O143); the compiler keeps no table of its own |
| serialization framework (data model, visitors) | `SERDE.md` (draft of the crate `serde`, parked, O183) |
| project file, editions, features, conditional compilation, build profiles | `PROJECT.md` (draft) |

---

## 9. Decisions log and open questions

Decided:

- **O1** (changed by O118) `add()`, `const add()` and `mut add()` are all valid. `mut` is the default, so writing it gives a warning (a lint, not a fault).
- **O2** Generic definitions take constraints: `<T: Trait + Other>` and `where T: Trait`.
- **O3** A newline after a binary operator is ignored.
- **O4** `else` may start the next line after `}`.
- **O5** Range expressions: `a..b`, `a..`, `..b`, `a..=b`, `..` (precedence 0, section 5.9).
- **O6** (`</` removed by O123) `?` is postfix, `#[..]` is an attribute, `</` is an ordinary binary operator, `expr.copy` is a postfix member, `this` is Rust's `self`, `where` follows the return type.
- **O7** The `{...}` in `.Variant{expr}` and `->Variant{expr}` is a block.
- **O8** Visibility on nested functions and locals is invalid.
- **O9** (`pub(this)` / `mut(this)` removed by O132) `pub(super)` / `mut(super)` are replaced by `pub(this)` / `mut(this)`; `this` means this package (every source file in one folder is one module).
- **O10** Fields are `name type`; a colon is only used in struct literals, named arguments and bounds.
- **O11** The method receiver is `this` (value) and `This` is the type, like Rust's `self` / `Self`. `self` is not a keyword.
- **O12** Trait impls are only written as `impl Trait{...}` (no `#[impl(Trait)]` attribute form).
- **O13** `.copy` is a postfix keyword member (like Rust's `.await`), not a method call; it is the only way to copy or clone (no `.clone()`), see 5.6.
- **O14** A function name can be used as a value: `option.map(function)` and `orInsertWith(T.)` (a bare `Type.` is the type's cast as a function value: `This.()` where no argument is expected, `This.(x)` where one is, as `str.` in 5.8).
- **O15** Naming: values, functions and methods are camelCase, types and traits are PascalCase, `const` items are SCREAMING_SNAKE_CASE.
- **O16** Type declarations: see 2.10.
- **O17** (fewer written lifetimes since O133 to O135) Lifetimes use Rust's syntax (`'a`, `'_`, `'static`, `'b: 'a`, `T: 'a`) and Rust's elision rules, see 3.1. A `'` followed by an identifier and no closing `'` is a lifetime, otherwise a char.
- **O18** Closures are `Fn{[params =>] body}` with Kotlin's implicit `it` (5.10); function traits are `Fn(A) R` with no `->` (3.2).
- **O19** (named tuples changed by O117) Tuple literals are `(1, 2)` (`(a,)` for one item) and named tuple literals are `{name: 1, name2: 2}`; the `.(..)` / `.{..}` spellings are gone, so no expression has to start with `.` (see 1.2, 5.7, section 6).
- **O14b** A static function is also a value: `addCrate(Crate.make)` (`Type.name` without a call).

Early questions (all decided):

- **P1** Decided: keep `<>` (not `[]`). `f[int](x)` is indistinguishable from indexing `f[i](x)` without name resolution, and `[]` is already array types (`[3]int`), array literals and indexing, so the parser could never decide on tokens alone. `<>` is resolved by the token scan in 5.2 plus the tight-spacing rule (decided: generics must touch the name and the `(`/`{`/`.`).
- **P2** The "newline before a closer needs a trailing comma" rule (1.2) is written for **every** comma list, not only enums (so `add(\n1,\n2\n)` is an error, like Go). Decided: it stays for every comma list; the one exception is the item lists of `import ( .. )` and `extern "C" ( .. )` (1.2 rule 6, O103).
- **P3** Decided: warnings and lints (`UnusedBinding`, `BidiControl`, `LeftoverDbg`) are diagnostics with a warning severity, reported next to faults; adding that channel is an implementation task.

**Decided after the mock-project review** (each is written into the section named):

- **O20** (replaced by O132: package default, three levels) *Item privacy:* no modifier = private to the **file**, `pub(this)` = package, `pub(crate)`, `pub`. Duplicate visible names in a package are a fault; no overloading (section 2, "Packages").
- **O21** *Struct-like variants are built with named arguments* (`Shape.Rect(w: 1, h: 2)`) and matched the same way (`.Rect(w:, h:)`), never with braces (5.6, 5.8).
- **O22** *A line starting with `.` always continues the previous line*; inferred `.Variant(..)` must follow `return`, `=>`, `:=`, `,` or a type (1.2, 5.8).
- **O23** *Binary-only operators may start a continuation line*; `-` `+` `*` `&` `!` `..` may not (1.2).
- **O24** *Patterns* are told apart lexically (lowercase binding, Uppercase variant/constant) and `x is pattern` replaces `matches!`/`if let` (5.6). There is **one** way to unwrap:
  the variant-access chain `x := opt.Some{it}.else{ return }` (5.8); there is no `let ... else` and no refutable declare.
- **O25** *Match arms* are separated by `,`, also after a block-bodied arm (changed by O105); the trailing `,` after the last arm is optional (5.6).
- **O26** (`undefined` replaced by O121) *No deferred declarations.* `undefined` and `unsafe` are keywords: `u8.(undefined)` is `0`, any other type zero-initialised and only inside `unsafe` (5.12).
- **O27** (lifetimes leave `<..>` with O140) *Generics and traits:* block head `Name<'a, T: Bound>::` with `where`, `impl From<X>{..}`, trait inheritance (`trait A<T>: B<T> + C {}`), associated types, `impl Trait` and `dyn Trait`
  (the keyword `dyn` is shared with `[dyn]T`), const generics, default type arguments (2.3, 2.9, 3).
- **O28** (array cast changed by O119) *Compact impl* when a trait has exactly one required method: `impl const Len len(&this) uint => this.size` (2.3). *Array cast* `List<T>::This.[array T] => ..` makes `List.[1, 2, 3]`; its parameter is `impl IntoIterator<T>`, or `impl ArrayCtor<T>` with `This.[array T impl Len]`, filled with a `[_]T` for literals and a length-plus-iterator value for generators (2.4).
- **O29** *Imports:* `crate.{A, B}`, `crate.a.*`, `pub import`; paths name folders, never files (2.1).
- **O30** *Attributes* on fields, variants, payloads, parameters, match arms, literal fields, imports, plus file-level `#![..]` (5.11).
- **O31** *Smaller additions:* `mut` parameter and `mut this`, `&'a this`, closure parameter types, assignment as a match-arm body, any base expression for an assignment place, tuple index `.0`, struct update `..expr`,
  `?T`, dotted type paths, `is` / `type` / `distinct` / `unsafe` / `undefined` as reserved words, `BYTES` literals, f-string escapes `{{ }}` and `{x:?}`, `\` line continuation, `fstr""` (`format_args!`) next to `f""` (`format!`).
  `str` is the prelude type `pub type str := distinct []u8` (owned default string), not a primitive; `str..` is its unsized pointee, `StringBuilder` is `distinct [dyn]u8` (3.3).
- **O32** *Not (yet) in the language:* inline `mod` blocks, `if let`, `matches!`, macros (may be added later).
- **O33** (`new` changed by O120) *Constructors:* Rust's `new` methods become static `make` methods (`Parser.make(src, file)`); `new` stays a keyword only for allocation (`new(x)`, `new dyn[..]`). `This.(x)` / `This.()` remain the one-argument cast and the default (2.3).
- **O34** (visibility changed by O132) *Tests:* a file named `test_*.sol` or any file under the crate-root `tests/` folder is a test file, skipped in normal builds; test files see `pub(this)` and wider within their package, `tests/` sees only `pub`; tests are `#[test]` functions (section 2, "Test files").
- **O35** *Unsized slices:* `[..]T` is the one unsized slice type (Rust's `[T]`); `[]T` is Rust's `Box<[T]>`, `[&]T` = `&[..]T`, `Arc<[..]T>` is Rust's `Arc<[T]>` (3.3).
- **O36** *Strings:* `str` is the default owned string (`distinct []u8`), `StringBuilder` is `distinct [dyn]u8` for building, and the unsized text type is spelled `str..` (postfix `..` = the unsized pointee of an owner type), so `&str..`, `Arc<str..>` work with one allocation (3.3).
- **O37** `&str` / `&mut str` are shorthand for `&str..` / `&mut str..` (and likewise `&O` for any `O` declared `distinct []U`), so function parameters are simply `greet(name &str)` (3.3).
- **O38** (count form removed by O123) *Generators:* `[for i in n => body]`, `[for el in list => f(el)]`, `[for i, el in list => ..]` and the count form `[for 3 => 0]`; the head is a `for` head (5.5) and an integer iterable means `0..n` (5.7).

- **O39** *Stacked marker impls:* `impl(Debug, Clone, AutoCopy) {}` (also `Type::impl(..) {}`) for traits with no required method; `impl<E> Trait{..}` gives one impl extra generics; the head of a method block may be an array type (`[dyn]Fault::impl Report`); a method block may extend a type of another package of the same crate (2.3).
- **O40** *Gap fixes from the mock rewrite:* the comma after a block arm is required (5.6, O105); payload patterns accept or-patterns, a lone `(..)`, `(p)` grouping and `()` (5.6); generic casts `This.<F>(v F)` (2.4);
  `where` may start the next line (1.2); there is **no shadowing**, a declaration may not reuse a visible name (4.1; inner blocks may shadow outer locals since O136); `return` in a closure leaves the closure, in `.else{}` the enclosing function (5.8, 5.10);
  attributes also on methods, casts, impls and enum variants (5.11); primitive type names are reserved words (1); `pub` items of test files are visible to test files of other packages of the crate (2); struct patterns in a condition need parentheses (5.6).

- **O41** (`const error` replaced by O122) *Compile-time code:* `const` on a function keeps meaning compile time (as in Rust); `const if` / `const for` / `const match` / `const error(..)` are compile-time statements usable in any body, `X.type` is a postfix keyword member giving the compile-time `TypeInfo` (`This.type`), `type` is also a compile-time type spelling, and `impl Trait{}` derives through default bodies that use reflection. There are no macros (5.13).

- **O42** *Implicit traits:* a trait marked `#[implicit]` is implemented for every type that does not exclude it with `#[no(..)]` and whose children all have it; explicit impls override, the explicit empty `impl Trait{}` is strict, `Eq`/`Ord`/`Hash` follow `PartialEq`/`PartialOrd`/`Eq` (5.14). Which traits those are, who may mark one and the crate switch are O154. `#[skip(Trait)]` on a field leaves it out of that trait (and out of the child rule).

- **O43** (spelled `This(..)` since O117) A struct literal may consist of `..` alone (`This{..}`), found while writing the miniLang project (5.7).

- **O44** *Enum values replace string enums:* `enum E as T (V = expr)` (2.8) gives every variant a constant value; the prelude adds `E.VARIANTS`, the cast `T.(e)` and `E.tryFrom(x)`, and an `as str` enum is `Display`. No `StrEnum` and no per-variant `#[str]`. `x is not pattern` (5.6).

- **O45** *Text conversions are explicit:* `&owned` is a `&str` (the shorthand reference), a `&str` becomes an owned `str` with `.copy` or `f".."`, nothing converts implicitly and there is no `.toString()` for turning text into text (3.3); `Display` still provides `toString()` for formatting a value (prelude).

- **O46** *Named-argument shorthand:* a trailing colon repeats the variable of that name, `Stmt.Let(name:, value:)` is `Stmt.Let(name: name, value: value)` (5.2, 5.8); no bare-identifier form.

- **O47** (built-in reborrow coercion added by O139) *Reference binding:* Rust's default binding modes (matching through `&`/`&mut` binds references, `&` patterns reset, no `ref` keyword, `mut` bindings by value only); `.copy` is the single copy/clone/own operation; reading through references is automatic for fields, methods, indexing and primitive operators (5.6).

- **O48** (replaced by O119) *Array cast length:* the default cast `This.[array T]` takes `impl IntoIterator<T>` (no length); `This.[array T impl Len]` takes `impl ArrayCtor<T>` and is for types that need the exact size. A generator over an iterator with no `Len` needs the default cast (`GeneratorNeedsLength` otherwise); a bare generator needs an expected type (2.4, 5.7).

- **O49** *Prelude decisions:* `never` is a primitive (the type of `panic(..)`, `unreachable()`, `return`); `Map`/`Set` are hash-ordered, with `VecMap` and `BTreeMap` also in the prelude; `a[i]` out of range panics and `a.get(i)` is the checked form; `assert`, `assertEq`, `assertNe` are test-file-only (`TestItemInNormalCode` elsewhere) and `debugAssert*` is allowed everywhere (active in debug builds); iterator adaptors are lazy, consumers eager (PRELUDE.md).

- **O50** `todo()` / `todo(msg)` (PRELUDE.md 3) is a prelude function of type `never`: it panics in debug builds and is the compile fault `TodoInRelease` in release builds. Serialization and `ParseError` are drafted in PRELUDE.md 6.

- **O51** *Serialization* is data-format agnostic like serde: `Serialize` / `Deserialize` traits (explicit since O154), `Serializer` / `Deserializer` with a visitor model, generated by `const` reflection (SERDE.md). It needs `const` code that can compute types, which 5.13 allows (`tupleOf`, `optionOf`, ..).

- **O53** *`Ok(())`:* a variant with a `none` payload is written bare, `Ok`, `.Done`, and matched bare; `Ok(())` remains legal (5.1).
- **O52** *Serde gaps:* generics may be written in front of a head that has no named type (`<E: Serialize> [dyn]E::impl ..`, `<T: ..> T::impl ..` for blanket impls, 2.3); `type` values are valid generic arguments (5.13); unused type parameters are allowed, unused lifetimes are not (3.1); reflection gets `fieldNames`, `variantNames`, `attrs.skips` and `construct` (5.13).

- **O54** *Last open items:* (1) compound assignment keeps its operator as `AssignOp` in the AST (4.2); (2) `where This: Sized` was dropped here; **brought back by O64**;
  (3) library names: there is no `Box`, an owned heap pointer is `*T` made by `new(x)`; `Arc.make(x)` and `Rc.make(x)` stay; `Std.Mem.replace` becomes the prelude function `replace(&mut place, value) T` (also `swap(&mut a, &mut b)`, `take(&mut place) T` for `Default` types); `intrinsic.debugAssert` is the prelude `debugAssert` (O49).

- **O55** *Operators and conversions (5.15):* operators are prelude traits (`Add`, `Neg`, `Index`/`IndexMut`, `Deref`, ..); operands of primitives must match, no implicit widening; `T.(x)` numeric is lossless only, `T.tryFrom` checked, `T.lossy` explicit; overflow panics in debug, wraps in release;
  `?` converts errors through `From` (the cast); `From` is the cast; `Deref` auto-derefs fields and methods but never coerces arguments.
- **O56** *Destruction (5.16):* `Drop` (exclusive with `AutoCopy`), reverse-order locals, declaration-order fields, panics unwind, `drop`/`forget`/`onExit` in the prelude, no `defer` statement.

- **O57** (renamed `#[pass]` by O124) *`#[?]`:* postfix `?` works on any union with `#[?]` variants (exactly one unmarked value variant); an early exit returns the same-named `#[?]` variant of the function's return type with the payload cast (5.15); `Option`, `Res` and the example `TryRes` are defined that way in the prelude.
- **O58** (labels only; locals may shadow in inner blocks since O136) *Control flow (5.17):* loop labels `'outer: for`, `break 'outer`, `continue 'outer` (no shadowing of labels); guards were already in 5.6; matches are exhaustive; `:=` takes irrefutable patterns only.
- **O59** *Trait objects (5.18):* object safety, `where This: Sized` takes a method out of the vtable, and receiver-less or generic methods are out too (O64), coercion only at annotated sites, variance inferred with no syntax, no associated type defaults, no specialization (the one exception: a named explicit impl wins over the implicit impl of the same trait, 5.14 rule 4 and 5.26).
- **O60** *Entry and global state (5.19):* `main()` / `main() Res<none, E: Display>`; `const` is inlined, `const` of a `Static` type (marker trait, no `static` keyword) has one address, `Sync`, compile-time initialised, `Lazy` for runtime init; crates may not cycle, packages may.
- **O61** *Concurrency (5.20):* `Send`/`Sync` auto traits, threads and scoped threads, `Arc/Mutex/RwLock/Atomic/Channel/Cell/RefCell/OnceCell/Lazy` in the library, no lock poisoning, `async`/`await` reserved.
- **O62** *FFI (5.21), import side reworked by O66:* `#[export("C")]`, `#[repr("C")]`, `Ptr`/`PtrMut`/`CStr` in `std.ffi`.
- **O63** *Docs and formatting (5.1, 5.11):* `///` and `//!` are `#[doc]`, Markdown with `sol` doc tests; format specs as Rust; `#[ignore]`, `bench_*.sol` with `#[bench]`; project file, editions, conditional compilation and the std package list in `PROJECT.md` and `PRELUDE.md` section 8.
- **O64** *`Sized` is back (5.18):* a prelude marker trait; type parameters are `Sized` unless `T: ?Sized`; `This` is `?Sized` in traits; `where This: Sized` marks a method as concrete-only and removes it from trait objects. Supersedes the `Sized` part of O54.
- **O65** (`new dyn` form replaced by O120) *Iteration shorthand (5.7):* `[for iter]` is `[for el in iter => el]`, also as `new dyn[for iter]` and `Type.[for iter]`.
- **O66** *`extern "C" ( .. )` blocks (5.21):* foreign functions are declared in a block, not by `#[extern]` on a bodiless function; the symbol is the unmangled name and `#[extern(name("sym"))]` renames it; `unsafe` is optional and per function, **safe is the default**; `extern` is a keyword.
- **O67** (`task.block` renamed by O127; `spawn` interleaved, `spawn.parallel` added by O141) *Async (5.22), reworked from the earlier Sol draft:* built-in runtime (`async main`), explicit `async`, postfix `.await`, structured `task { }` / `spawn { }` returning `Task<T>` (awaited inside its scope, no detached spawns, `handle.await` is `Res<T, PanicInfo>`), `task.block { }` from sync code, async channels, cooperative `cancel()`, no actors, **no `select`** (library `timeout` and `race` instead). `task spawn async await` are keywords; threads start with `thread.start`.
- **O68** *FFI callbacks:* the type `extern "C" Fn(A) R`; capture-free function items coerce at annotated sites, closures never; context is a manual `PtrMut<CVoid>` (5.21; `PtrMut<u8>` before O149).
- **O69** (`&[N]T` to `[&]T` is the O139 coercion) *Literals and bindings:* `&[a, b]` for a slice, no implicit array-to-slice coercion, empty `[]` typed by context (5.7); unused bindings warn unless named `_x`, which still lives to the end of the scope (4.1).
- **O70** (declaring package, `mut(crate)` only, since O132) *Field assignment:* allowed in the declaring file; elsewhere only with `mut(this)` / `mut(crate)`; `pub` is for reading (2.6).
- **O71** (framed as mirroring `Fn{..}` by O131) *Function shorthand in variant blocks (5.8):* a variant block whose whole body is one bare function path applies it to the payload (`res.Err{panic}`); values stay values; arity is checked.
- **O72** *`select` removed:* racing is the library functions `timeout` and `race`; the `select` keyword is gone (5.22).
- **O73** *Async loose ends (5.22):* a task cancelled with `handle.cancel()` and then awaited gives `Err(PanicInfo)` whose `isCancelled()` is true (no extra variant; a cancelled task never produces a value); `#[test]` and `#[bench]` functions may be `async` and run inside the test runtime's `task.blocking`; `timeout` on a future that was already finished returns `Ok` even if the limit is zero.

- **O74** *Slice and array patterns (5.23):* `[a, b]`, `[first, ..rest]`, `[.., last]`; one `..` per pattern; rest binds a slice; lengths count for exhaustiveness.
- **O75** *Literals (5.24):* numeric suffixes `1u8`, exponent floats without a dot (`2e9`) but never `1.` or `.5`, fixed escape list, `\u{..}`, raw strings `r#".."#`, strings span lines, `char` is a scalar, `str` slices by byte range, no `s[i]`.
- **O76** *Closure capture (5.25):* inferred per variable (borrow, mutable borrow, move), the closure kind follows; `move Fn{..}` forces move (contextual keyword); bounds like `'static`/`Send` move automatically; recursion through nested functions.
- **O77** *Method clashes and coherence (5.26):* inherent before trait, `AmbiguousMethod` between two traits in scope, resolved with `Trait.m(x)` / `Type.Trait.make()` (plain paths, checker only), `OverlappingImpl`, no specialization.
- **O78** *Rust-style iterators (5.27):* `Iterator` is implemented by hand on a type, no generators and no `yield`; `std.iter` helpers (`fromFn`, `successors`, `unfold`, `repeat`, `once`, `chain`, `zip`).
- **O79** *No `Pin` in the surface (5.28):* `Future` is sealed, futures come from `async` and `std.task`, `oneshot` bridges callbacks.
- **O80** *Const limits (5.29):* step budget (default 10 000 000, `constFuel`), depth 256, panic in const is a compile error, results must be static data.
- **O81** *Panics (5.30):* `PanicInfo`, `std.panic.catch`, `setHook`, abort across `extern "C"` and in double panic, exit status 101 / 134.
- **O82** (unions merged into `enum` by O111) *Raw pointers (5.31):* `Ptr<T>` / `PtrMut<T>` (making safe, using `unsafe`), `transmute` with a size check, `sizeOf/alignOf/offsetOf`, `repr` attributes, unions always tagged, no inline asm.
- **O83** *Allocation levels (5.32):* `core` / `alloc` / `std` via `[info] level`, `#[globalAllocator]` on a `Static` const, OOM hook and `try*` forms, `#[panicHandler]` for `core`.
- **O84** *Numerics (5.33):* pointer-sized `int`/`uint`, `i128`/`u128`, panicking division by zero, IEEE floats with `totalCmp` and `Total<f64>`, saturating `lossy` float-to-int, shortest round-trip printing.
- **O85** *Tooling (PROJECT.md):* registry dependencies, `Sol.lock`, `sol fmt` canonical style.

- **O86** *Caller location (5.34):* `#[track]` passes the call site as a hidden argument, `here()`, `Location`; `assert`/`assertEq`/panicking helpers are tracked; `assert` copies the argument source text (intrinsic).
- **O87** *`Any` (5.35):* automatic for non-borrowing types, `is/downcastRef/downcastMut/downcast`, `typeId`, `typeName`, `Error: Any`.
- **O88** *Struct update rules (5.36):* partial move from the base, `..base.copy` when it must survive, no reference base, private fields need assign rights, `..` last.
- **O89** *Labeled blocks (5.37):* `'a: { .. break 'a v .. }`; `continue` needs a loop; unlabeled `break` never targets a block.
- **O90** *Default parameters (5.38):* evaluated per call in the definition scope, skipped by naming, not repeated in impls, not part of a function's type.
- **O91** *Atomics (5.39):* `Order` is a defaulted last parameter with default `SeqCst`; invalid combinations are compile errors; C++20 model; the synchronizing operations are listed.
- **O92** *Thread-locals (5.40):* `ThreadLocal<T>` is a `Static` type with a lazy capture-free initializer and `with`; no use across `.await`.
- **O93** (quantified only when used nowhere else in the signature, O140) *Higher-ranked bounds (5.41):* undeclared lifetimes inside an `Fn(..)` bound are universally quantified; no `for<'a>` syntax.
- **O94** *Source text (1.3):* UTF-8, BOM skipped, CRLF ok, ASCII identifiers, bidi controls rejected outside strings and comments, nesting limit 256.
- **O95** *`dbg` (5.42):* tracked, prints source text and value, returns the value, lint `LeftoverDbg`.
- **O96** *Build scripts and embedding (PROJECT.md 5):* `build.sol`, `[build-dependencies]`, `sol:` directives, generated packages overlay `src`, `embedStr` / `embedBytes`.
- **O97** *Targets (PROJECT.md 6):* `--target`, `[target.<name or condition>]` tables, `family` and `target` names, `UnsupportedOnTarget`.
- **O98** *Profile knobs (PROJECT.md 1):* `lto`, `strip`, `codegenUnits`, `debugInfo`, `incremental`.
- **O99** *Test harness (PROJECT.md 7):* parallel tests with captured output, `#[timeout]`, `#[shouldPanic]`, filters, tests returning `Res`, `--list`.
- **O100** *`Len` and `distinct` (2.4, 3.3, 5.31):* `Len` has provided `isEmpty` / `isNotEmpty`; every array type has a builtin inherent `len()`, `str` writes its own; a `distinct` type has the cast to its base by default (shared references free, `&mut` needs `unsafe`, `#[noBaseCast]` turns it off); the compact impl form needs exactly one *required* method; `Ptr<u8>.(&str)` and `Ptr<u8>.(&[N]u8)` are builtin casts.
- **O101** *Path roots (5.43):* (the import group item `this` is gone too: the package itself and its members are `import crate.{a, a.{f, g}}`;) `crate.` and `extern.` start a full path in expressions, types and patterns without an `import`; `crate.this` is the current package (and the standalone import form `crate.a.this` is gone: with `PackageItemClash` `import crate.a` already names the package); no new keyword, no `super` (use `import`); a bare identifier is never a package (local wins); a package and an item of the same name in one package is `PackageItemClash`.
- **O102** (struct literals no longer need it since O117) *Conditions:* in `if`/`for`/`match` conditions a `{` never continues the expression, so `.IDENT {` / `->IDENT {` is not a variant access block (`if this.done { .. }` reads the field); a variant access in a condition is parenthesised, like a struct literal (5.4, 5.8, section 6).
- **O103** *Item lists in parentheses:* inside `import ( .. )` and `extern "C" ( .. )` a newline separates items and no trailing comma is needed before `)` (1.2 rule 6).
- **O104** (spelling changed by O117) *No tuple structs:* a struct is destructured only with braces (`Wrapper{x} := w`); `Wrapper(x) := w` is a fault (4.1, 5.17, section 6 rule 5).
- **O105** *Match-arm commas are always required* between arms, also after a block body; the trailing comma is optional (5.6). Replaces the block-arm exception of O25 and O40.
- **O106** *`+` after a function type* bounds the whole `Fn`/`FnMut`/`FnOnce` type: `Fn() T + Send` is `Fn() T` and `Send` (3.2).
- **O107** *`#[noBaseCast]`* on a `distinct` declaration turns off its default cast to the base type (2.10).
- **O108** (literal spelling changed by O117) *Clean-up:* statement rule 2 needs the `:=` after the scanned type (section 6); structs are built only with struct literals `Type{..}` (5.15, 5.38); global constants are SCREAMING_SNAKE_CASE in the examples (2.5); section 3 is ordered 3.1, 3.2, 3.3; Rust-only spellings (`&[u8]`, `impl .. for T`, `Box`, `.clone()`) replaced by sol syntax.
- **O109** *Package visibility:* packages (folders) have no visibility and are all reachable, also from other crates; only items have visibility, so there is no `mod`-style declaration. A re-export may **widen**: a `pub import` gives the new path the import's visibility, so a `pub(crate)` item can be published under a facade path while its own path stays crate-only (`DoubleExport` lint for a `pub` item that is also re-exported). No package privacy inside a crate: a hard boundary is a separate crate (2, 2.1).
- **O110** *Rust crates (5.44, later):* a `{ rust = ".." }` dependency in `Sol.toml` is imported like a sol crate; the build generates a Rust shim crate (C-ABI wrappers for what sol uses) and the sol declarations from rustdoc's JSON, so calls cross through the C interface but sol borrow-checks the real Rust signatures; fixed type and name mapping (`snake_case` -> `camelCase`, `new` -> `make`), shared global allocator, generics instantiated per use (Rust type arguments first), panics converted at the boundary, no `extern "Rust"` block, no macros and no async in the first version.
- **O111** (`as &str` implies `'static` since O134) *One `enum` (2.7):* `union` is gone; an `enum` variant may have a payload, a value, both or neither. `as T` takes an integer, `char`, `bool` or `&'static str` (spelled out, no longer `as str`); values are compile-time constants (inlined, or one address for a `Static` type). For an integer `T` the value **is** the tag stored in memory (C layout); for other types the values are a table and the compiler picks the tag. A variant with `#[if(..)]` and the one after it need explicit values (`ConditionalImplicitValue`). `Option`, `Res`, `Poll`, `Either` are `enum`s; reflection has one `EnumInfo` whose `VariantInfo` has an optional payload and value.
- **O112** *Tags and values (2.7):* no `.tag()` / `.value()` members (they would clash with user methods or reserve common names); the value is the cast to the `as` type (`u8.(e)`, `<&'static str>.(&e)`), the tag is the prelude `Tag<E>` (`Tag<E>.(&e)`, `Tag<E>.tryFrom(v)`, `Tag<E>.VARIANTS`). `E.tryFrom(v)` and `E.VARIANTS` exist only when no variant has a payload. Checked conversions stay `T.tryFrom(x)`; `<?T>.(x)` is the ordinary cast to `Option<T>`.
- **O113** *Enums in FFI (5.21):* an enum type in an `extern "C"` return position (or behind a pointer C writes) is `NotFfiSafe`; declare the integer and use `E.tryFrom(raw)`.
- **O114** *Bit flags (2.8):* `#[bitflags]` on an integer `as` enum: left-out values are `1`, then the previous `<< 1`; every value is one bit (`NotOneBit`); the attribute implements `BitFlags` (a hand-written impl is `ManualBitFlags`). `a | b` gives the prelude set `Flags<E>`, the enum itself always holds one variant (exhaustive `match`); named combinations are constants of `Flags<E>`. Unknown bits are kept (like `from_bits_retain`), so `Flags<E>` is FFI-safe everywhere; `truncate` / `tryFrom` clear or reject them.
- **O115** *Casts to types that do not start with a name (2.4):* written in angle brackets, `<&[..]u8>.(&text)`, `<*int>.()`, `<&'static str>.(e)`; the `Type.` family stays for named and array types, and `&int.(x)` stays the borrow of a cast. Which casts exist is decided by impls (`<&int>.()` has none).
- **O116** *Serialization ignores values (5.13):* enums serialize by variant name; an enum with any payload variant uses the union format; `as` values never reach the wire, so renaming a variant changes the format and changing a value does not. A `Flags<E>` serializes as the names of its known bits.

- **O117** *Named construction uses parentheses:* struct literals are calls with named arguments, `Data(text:, value: 2, ..)`; named tuples are `(id: 1, name:)`; struct-like variants are declared like a parameter list,
  `Rect(w int, h int)`. Patterns follow: `Run(result:, ..) := r`, `(id:, name: n) := t`, `.Rect(w:, h:)` (named fields are always matched by name). No literal uses braces, so a `{` in expression
  position is always a block: the struct-literal rules for conditions and statement rule 8 are gone (5.4, 5.6, 5.7, section 6). The struct update `..` / `..expr` is a last range argument that the checker reads.
- **O118** *No `mut` function modifier:* `mut add()` is a fault; function modifiers are `const` and `unsafe` (and `async` later). `mut` stays on bindings and `this` (2.2, 4.1).
- **O119** *One array cast:* `This.[array T]` takes `impl IntoIterator<T>`; a type that wants the exact size reads `sizeHint()`, which is exact for literals and generators over a `Len` value.
  `This.[array T impl Len]`, `ArrayCtor` and `GeneratorNeedsLength` are gone (2.4, 5.7).
- **O120** *`new` is a function:* `new(v T) *T` is a prelude function at the `alloc` level and no longer a keyword; `new[..]` / `new dyn[..]` are gone, arrays use the array cast (`[dyn]int.[1, 2]`).
  Rust's `new` methods still map to `make` (O33, 5.44), as the naming convention for constructors.
- **O121** *`zeroed<T>()` replaces `undefined`:* an `unsafe` prelude function in `core`; primitives use their default cast (`u8.()`); `undefined` is no longer a keyword (5.12).
- **O122** *`constPanic(msg)` replaces `const error(msg)`:* a prelude function evaluated by the compiler where it is kept, fault `ConstPanic` (5.13).
- **O123** *Fewer forms:* the count-only generator `[for 3 => 0]` is gone (write `[for _ in 3 => 0]`, 5.7); the root operator `</` is gone (use `x.root(n)`, 5.15).
- **O124** *`#[pass]` replaces `#[?]`:* attribute names are always identifiers; the fault is `MisplacedPassAttribute` (5.11, 5.15).
- **O125** (`mut(this)` removed by O132) *Reviewed and kept:* the compact impl `impl Len len(..) => ..` and the method block after a declaration `struct X(..)::{..}` (readable shorthands with the same logic as the long forms), `limit` on `for`, `move Fn{}`, field `mut(this)` / `mut(crate)`, and `is not`.

- **O126** *Limited types (2.10):* `type Percent := u8 limit 0..=100`; `limit` appears only at the end of a type declaration (not a type expression), on an integer or `char` base, with literal or constant bounds.
  The type is structural, conceptually `Limit<u8, 0..=100>`: two declarations with the same bounds are aliases of one type, and `distinct` makes a nominal one. `tryFrom` is the only way in (no cast, no literal conversion), the base cast `u8.(p)` the way out; no arithmetic or bit operators, but comparisons, `match` with range-aware exhaustiveness
  and the implicit traits; the values outside the range are niches. `limit` on a `for` loop stays.
- **O127** *`task` and `spawn` stay keywords (5.22);* the sync-side entry is renamed `task.blocking { }` (fault `TaskBlockingInAsync`). The library form (`scope(Fn{s => s.spawn(..)})`) was rejected: it needs async closures,
  changes what `return` and `?` mean in the body, and puts scope lifetimes in signatures.

- **O128** *Async closures (5.22):* `async Fn{..}` with the type `async Fn(A) R` (`R` is the awaited result; also `async FnMut` / `async FnOnce`), spelled like `extern "C" Fn`; `async move Fn{..}`;
  async function items are `async Fn` values. No `async { }` blocks: `std.task` functions take `impl IntoFuture<T>`, implemented by futures and `async FnOnce() T`, so inline work is an async closure.
- **O129** *Spaced generic arguments (5.2):* the tight-generics rule stays; a comparison chain that would be a valid generic call without the spaces around `<` / `>` reports `SpacedGenericArgs` with the tight spelling as the fix, instead of the non-chainable comparison fault.
- **O130** *Variant chains are non-exhaustive (5.8):* the result type follows the remaining (unnamed) variants: none gives the blocks' common type,
  one with payload `P` unwraps to `P` (several fields: a tuple or named tuple), one with a `none` payload gives `()`, two or more give the enum itself; blocks never change
  the enum's type (that is `->V{..}`). `op.None{0}` is `unwrap_or`, `res.Err{ return }` is let-else. Replaces the contradictory "must name every variant / `none` where missed" text;
  a chain never panics. Adding a variant can change a chain's type, noted in 5.8.
- **O131** *Variant blocks mirror closures (5.8):* `.V{..}` / `->V{..}` hold what a `Fn{..}` holds: `it`, `binding =>`, or a function that is applied to the payload (`.Err{function}` reads like `.map(function)`, any function, not only `panic`). Unlike a closure, `return`, `break` and `?` act on the enclosing function or loop.
- **O132** *Package-default visibility (2, 2.1, 2.6):* three levels: no modifier = the package, `pub(crate)`, `pub`; there is no file level, so how a package is split into files never changes visibility. Fields are readable and assignable in the declaring package by default; `mut(crate)` widens assignment (`mut(this)` is gone). Same-named helpers in one package are `DuplicateItem` (use distinct names or nested functions). The encapsulation boundary for an invariant is a child package. Imports stay file-scoped unless `pub`/`pub(crate)` (a re-export). Replaces O20's file default and `pub(this)` (O9).
- **O133** (marker in expressions refined by O138; the full form and `ViewWithLifetimes` replaced by O140) *View types (3.1):* a struct or enum that holds references is declared `struct Name&(..)` / `struct Name<T>&(..)` / `enum Name&(..)` and written `Name&` / `Name&'a` as a type,
  like a reference (elision applies to it the same way); it has one hidden lifetime, named `'This` in its own method blocks and impls (`This` = the view with `'This`).
  Names used as namespaces (static calls, literals, variants, patterns, block heads) have no `&` (O138). `T: 'This` is inferred. Faults: `MissingViewMarker`, `NotAView`, `ViewWithLifetimes`, `MutBorrowsView` (behind a `&mut` the
  view's lifetime may not appear again: hold the inner view by value or use the full form). The full form `struct Pair<'a, 'b>(..)` stays for several lifetimes; a Rust type with
  one lifetime parameter is a view type in the bridge (5.44).
- **O134** *`'static` implied for constants (2.7, 3.1):* an elided lifetime in an enum's `as` type is `'static`, as in `const` and globals: `enum Symbol as &str (..)`; another
  lifetime there is `NonStaticEnumValue`.
- **O135** *Elision rule 4 (3.1):* with several input lifetimes and no `this`, an elided output lifetime borrows from all inputs (`longest(a &str, b &str) &str`); named
  lifetimes say when it borrows from fewer. An elided output with no input lifetime stays `MissingLifetime`.
- **O136** *Shadowing in inner blocks (4.1):* a declaration may reuse the name of a local of an enclosing block (parameters and head bindings count as enclosing the body: `line := line.trim()` in a `for` body); after the block the outer name is visible again. Redeclaring in the same scope and hiding an item (package function or constant, import, prelude type) stay `ShadowedName`. Nested `it` is the innermost one. Labels keep `ShadowedLabel`.
- **O137** *Where a variant chain ends (5.8):* a chain is one run of consecutive `.V{..}` blocks (optional `.else{..}` last) on the enum of the value it starts on; a field, method call, `?`, `->V{..}` or parentheses end it. A variant outside that enum is `UnknownChainVariant`; to chain on an unwrapped result, end the chain first (a second statement or parentheses). Chain boundaries need no types.
- **O138** *Types carry the view marker (3.1, 2.4):* wherever a type is written, also inside an expression (generic arguments, cast targets `[dyn]Spanned&.()`, `Token&.(x)`), a view type has its `&`; where its name is a namespace (static calls, struct literals, variant paths, patterns, block heads) it has none (`ViewMarkerOnName`). One spelling per type; refines O133.
- **O139** *Reborrow coercion for built-in pointers (5.15):* where the expected type is known (the sites of 5.18), `&&T` becomes `&T`, `&*T` becomes `&T`, and `&[dyn]T` / `&[]T` / `&[N]T` become `[&]T` (with `&mut` likewise); no user code runs, library and user `Deref` types still need `&*`, never used for generic inference. Removes `&**left`, `*name` and `&v[..]` from tree-walking code.
- **O140** *Lifetimes after `&`, never in `<..>` (3.1):* a type declares its lifetimes after its name and generics, `&` (one hidden, `'This`) or `&['a, 'b: 'a]` (named; traits always named, `trait Visitor&['de]`), and is used as `Pair&` (all elided), `Lexer&'a` (exactly one) or `Pair&['a, 'b]`; the full form `Pair<'a, 'b>` is gone. Functions and methods declare no lifetimes: a named one is introduced by its first use in the signature (`longest(a &'a str, b &'a str) &'a str`, bounds in `where 'b: 'a`); block and impl heads may name or introduce them (`Pair&['a, 'b]::{..}`, `Config::impl Visitor&'de {..}`); a body introduces none. A lifetime used only in `Fn(..)` bounds stays higher-ranked (O93). Faults: `LifetimeInGenerics`, `LifetimeCount`, `SingleUseLifetime` (a signature lifetime used once, usually a typo); `ViewWithLifetimes` is gone. `<..>` holds only types, consts and associated-type bindings.
- **O141** *Interleaved `spawn`, explicit `spawn.parallel` (5.22):* a plain `spawn` is concurrent, not parallel: the spawns of one `task { }` are driven with the code around them as part of the enclosing future (Rust's `join!`), on one thread, taking turns at `.await`, so they need no `Send`/`Sync` (an `Rc` or `Cell` may be shared). `spawn.parallel { }` runs on a worker thread with the old `Send`/`Sync` rules. Same `Task<T>`, same structured rules. Chosen while designing gol (reference-counted sibling of sol) so that `spawn` means the same in both languages and the common case needs no thread-safety bounds; CPU-heavy work is written `spawn.parallel`.
- **O142** *Rust spellings (7.1):* a Rust spelling (`fn`, `let`, `x: T`, `-> T`, `|x| e`, `impl T for X`, `X::f()`, `as`, macros, `Vec`/`Option`/`String`, `.unwrap()`, ..) is a hard fault, `RustSpelling`, and the parser continues as if it were the sol spelling. `fn let loop while self Self use mod` become reserved words that sol never uses, so the hint always fires. Each table entry has a **safe** fix (same meaning, syntax only) or a **suggested** one (a guess or a change in meaning, `e as T` included); `sol fix` applies the safe ones, `sol fix --suggested` both, `sol check --json` lists both. Names are hinted only at lookup, when the name does not resolve. `sol fix` never renames a definition; snake_case names are the lint `RustStyleName`. Chosen so agents trained on Rust get one-step corrections; the tables are also the Rust-to-sol page of the agent reference.
- **O143** *Operators bound in the prelude (5.15):* the prelude marks the method each operator calls with `#[operator("<")]` on a trait method, so the operator table is sol source instead of a table in the compiler. `std` only (`OperatorOutsideStd`); trait methods only (`OperatorNotOnTraitMethod`); a token of the 5.15 table as a string (`UnknownOperator`); one method per operator (`DuplicateOperator`); a missing binding is `MissingLangItem`, reported lazily. `<` `<=` `>` `>=` now call `lt` `le` `gt` `ge` (defaults over `partialCmp`, overridable for speed) and `!=` calls `ne`, as in Rust. Not a user feature: a general `#[alias]` would let any method take an operator, so a `PartialOrd` bound would no longer say what `<` does.
- **O144** *Unterminated block comment (1):* block comments nest (as the lexer already does); a `/*` without its matching `*/` is `UnterminatedComment`, reported at the `/*`, and the comment runs to `EndFile`. Before, the rest of the file vanished without a fault. Found by the code review (docs/review.md, T3).
- **O145** *`**` and `&&` at the start of a line (1.2, 5):* they stay binary-only for the newline rule, so a line that starts with them continues the previous one; inside a line, in prefix position, the parser splits them into two prefix operators (`**p` is `*(*p)`, `&&x` is `&(&x)`), the way `>>` is split in generics. A statement that starts with a double deref is written `*(*p) = 3`. Found by the code review (P6).
- **O146** *Positional struct patterns are a checker fault (4.1, 5.17, 6):* the parser accepts `Name(a, b)` in every pattern position, because a struct and a variant look alike; the checker reports a positional field on a struct as `PositionalStructPattern` (struct fields are always named, there are no tuple structs) and a variant in a `:=` as `RefutableBinding`. Classifier rule 5 no longer reads as a syntax rule.
- **O147** *`DuplicateItem` covers members (2, 2.3):* per owner, two fields, variants, trait items or methods of one name are `DuplicateItem`, also across method blocks and files; a variant and a method of one name on one enum too. A field and a method stay `FieldMethodClash`. Checked eagerly in collect, like items.
- **O148** *The orphan rule looks through plain aliases (2.3, 2.10):* a plain `type` is the same type, so a method block or trait impl on an alias of a foreign type is judged as one on that type (`OrphanMethod`); `distinct` is the way to a local type that takes any method.
- **O149** *C types (5.21):* the target-dependent C types (`CChar`, `CInt`, `CLong`, `CSize`, `CWChar`, `CVoid`, ..) are `distinct` types of `std.ffi`, sized by the `Target`; casts are lossless only when they are lossless on every target, otherwise `tryFrom` / `lossy`; no arithmetic; `int`, `uint` and `char` in a C signature are `NotCType` with a suggested fix. Fixed widths stay C's `intN_t`. Rejected: plain aliases (Rust's `c_long`), which compile on Linux and break on Windows.
- **O150** *C variadics (5.21):* an `extern "C"` function may end in `..` (C's `...`), only last and after a named parameter (`MisplacedVariadic`), only in a block: sol imports variadics and never defines them; the declaration must be `unsafe` (`SafeVariadic`); extra arguments are plain positional arguments with a known type (`UntypedVariadic`) that is already C-promoted (`NotVariadicType`, suggested widening). Rejected: a named `args varargs` parameter with a `varargs.[..]` call, because variadic arguments are not an array (each is passed by its own type) and a literal list cannot mix types.
- **O151** *C string literals (5.24):* `c"text"` (and `cr"..."`) is a `CStr` over `'static` data with a NUL added; a NUL inside is `NulInCString`; it shares storage with the `"text"` literal, whose `len()` does not count the NUL placed after it.
- **O152** *Anchored pointer references (3.1, 5.31):* no lifetime appears only in a result, `unsafe` functions included (no unbounded lifetimes). A reference from a `Ptr` / `PtrMut` takes its lifetime from an anchor argument: `asRefIn(anchor)`, `sliceIn(len, anchor)`, `asMutIn(&mut anchor)`, `sliceMutIn(len, &mut anchor)`; memory that lives forever is `asStatic()` / `sliceStatic(len)` by name. Replaces `asRef()` / `asMut()`. Rejected: Rust's unbounded lifetime chosen by the caller, which lets a reference outlive its owner without a fault.
- **O153** *Limited loops (5.5):* `for <head> limit N { } else { }`; `else` is required (`LimitWithoutElse`) and needs a `limit` (`ElseWithoutLimit`, not Python's for-else); `N` is a `uint` evaluated once, rounds count when they start (`continue` included), `limit 0` is allowed (warning `ZeroLimit` when constant); after `N` rounds the loop looks ahead once and runs `else` only if another round would start, binding the fetched item as `it` for `for x in it`; `break`/`continue` in `else` act on the enclosing loop (warning `ContinueInLimitElse`); only the headless loop gives a value (`break value`, the `else` block), a `break value` in a loop with a head is `BreakValueWithHead`. Rejected: a limit that panics or stops silently, and `else` running after exactly `N` rounds.
- **O154** *Fewer implicit traits, `std` only (5.14, amends O42 and O51):* implicit for every type are `Clone Debug Hash PartialEq Eq`; `PartialOrd Ord` only for `distinct` types whose base has them (`#[implicit(distinct)]`), because a struct or enum would get its declaration order; `Serialize Deserialize` are explicit. `#[implicit]` is for `std` (`ImplicitOutsideStd`): other crates' traits are asked for per type. The crate switch is `#![implicit(none)]` only; an impl is always as visible as its type. An explicit empty impl on a generic type writes its bounds. `#[debug(expr)]` replaces the text of a field, variant or type in the generated `Debug`. A hand-written `PartialOrd` or `PartialEq` next to a generated other one is trusted, as in Rust. Rejected: visibility-limited implicit impls (every trait lookup would depend on who asks), inferred bounds on empty impls and on generic functions (a hidden part of the public API), and printing `<no Debug>` for a type with `#[no(Debug)]`.
- **O155** *Fault names (5.45, 5.46):* the names for the errors the grammar described without one, found while implementing: `MismatchedTypes`, `CannotInfer`, `TypeArgumentCount`, `BoundNotMet`, `UnexpectedArgument`, `UnknownArgument`, `DuplicateArgument`, `MissingTraitItem`, `UnknownTraitItem`, `TraitItemMismatch`, `MissingPatternField`, `AssignToImmutable`, `UnsafeCall`, `TypeCycle`, `InfiniteSize`, `TypeTooLarge`, and `CannotDerive` for an `AutoCopy` type with a part that is not. Of the pairs that clashed `LiteralOutOfRange`, `OverlappingImpl` and `ConstFuelExhausted` stay.
- **O156** *Rules written down as built (4.2, 5.5, 5.16, 5.38, 5.45):* the borrow rules and faults are Rust's; an assignment evaluates its value before its place; omitted defaults are evaluated after the written arguments; a loop body may end in a value, which is dropped; which types are `AutoCopy` without an impl.
- **O157** *Small rules:* an integer literal is never a float (5.24); an `if` without `else` may not end in a value, a `;` drops it (5.4; rejected: dropping it silently, as a loop body does); `#[operator("-")]` is prefix or binary by the parameters of the method (5.15); an integer `**` with a negative exponent and `MIN % -1` panic; writing through a `PtrMut` drops nothing (5.16); no default for an associated type (2.9); a method that names `This` beyond its receiver is not in a trait object (5.18); an alias of a type that borrows is a view and has its `&` (2.10).
- **O158** *`Debug.debug` and `Formatter&` (5.1):* `Debug` has the method `debug`, `Display` has `fmt`, because both traits are always in scope and every type has `Debug` (O154): one name would make every `x.fmt(f)` ambiguous. `Formatter` holds a `&mut`, so it is a view and is written `f &mut Formatter&`, without an exception for `std`. Both methods return `Res<none, FmtError>`.
- **O159** *Items in a body (4.5):* a function, struct, enum, type declaration and import may stand in a body, scoped to its block and without visibility; they see nothing of the function around them. Methods and impls only for a type of the same block (`NonLocalImpl`; Rust allows others and has a lint against them), and never in the short form `Count::add(..)`, which in a body would hide the Rust spelling `X::f()`. Rejected for now: `trait` in a body (rare, and it would need `int::impl LocalTrait`).
- **O160** *Member types (2.11):* a struct, enum or type declaration in the block attached to a type is its member, `This.Entry` and `MyMap.Entry`. It has the owner's type parameters, unlike a type in a body, because `This` has them; it does not have the owner's lifetimes. Rejected: a bare `Entry` in the owner (functions of a type are named through it too), member types in a separate block or below another member type.
- **O161** *Into a `distinct` type (2.10, 3.3, 5.15):* `T.(base)` is a built-in cast whose visibility stands before the base, `distinct pub u32`, and is the package without one, as for a struct field, so an invariant is safe unless the author opens it. It cannot be redefined, there is no automatic `T.()`, and a limited type keeps `tryFrom` only. `[]T.(list)` makes a `[]T` from a `[dyn]T`. Rejected: open to everyone with an attribute to close it (a forgotten attribute would let any crate make an invalid `str`).
- **O162** *Numeric casts stay lossless (5.15, 5.33):* `T.(x)` never loses anything, whatever the strictness level; where it might, `LossyCast` makes the author choose `tryFrom` (it may not fit) or `lossy` (the loss is meant). Three spellings are the price of a cast that needs no second look. Rejected: accept a lossy `T.(x)` by default and refuse it at a stricter level (who makes the mistake has not raised the level); panic in debug and wrap in release, as `+` does (not fitting is common in a narrowing cast, and the wrong value would pass silently); always panic (a compile fault becomes a crash in production).
- **O163** *Formatting (1, 5.1):* `fstr".."` is a `FmtArgs&` of `std.fmt`, a named view that is `Display`, so signatures and fields can hold it. A user's `Sink` gets a formatter with `Formatter.(&mut sink)`, or uses the provided `sink.writeFmt(args)`. `&T` and `&mut T` have the `Display` and `Debug` of `T`. Rejected: the other traits on `&T` too, as Rust has.
- **O164** *Reflection (5.13):* a field is read with `field.get(value)`, not a prelude function `get`, whose name nobody else could use. `name()` is the bare name, `fullName()` the rest. Computed types stand in bodies only (`ComputedTypeInSignature`). `constPanic` in an ordinary branch of a `const` function fires when that branch runs; a call of a non-`const` function is `NotConst`.
- **O165** *References and `distinct` (2.10, 3.3, amends O107 and O161):* the cast into a `distinct` type on a shared reference is `unsafe` with the visibility of the cast by value; `#[noBaseCast]` does not bind the declaring package; `&Name` of a `distinct` of a `distinct []U` is a pointer and a length. A missing `unsafe` is `UnsafeCast`.
- **O166** *Constants (2.3, 2.5, 3, 5.15):* an untyped integer constant is an `int` and does not adapt to its use; Go's untyped constants were rejected because `N` would have no type of its own. An array length is any `uint` constant expression. A method block may declare constants. `PatternInConst`; `ConstDivideByZero` and `ConstOverflow` instead of `ConstPanic` for divisions.
- **O167** *Calls and defaults (5.26, 5.38):* `Point.read(&p)` calls a method through its type; `p.make()` without a receiver is `NotAMethod`. A default decides the type of an `impl Trait` parameter, may read `this` and cannot jump out (`JumpInDefault`).
- **O168** *Small rules found while implementing:* an associated type names its lifetime (3.1); `MutBorrowsView` with named lifetimes; or-patterns bind alike (5.6); `DuplicatePackage` for `src/tests` next to `tests/` (2); `import json` (2.1); `1_` is a fault (1); references as parameters of C functions, and casts between C types (5.21); `MultipleMain` is dropped for `DuplicateItem` (5.19); the value-variant faults are at the `?` (5.15).
- **O169** *One block for several imports (2.1):* imports of one visibility in a row are the warning `SeparateImports`, once per run, with a safe fix that writes one `import ( .. )`. A comment, an attribute or another item between them ends the run. It is a warning at every strictness level. Rejected: a fault, because separate imports mean the same.
- **O170** *Style warnings and Rust spellings (4.3, 5.1, 7.1):* `RedundantReturn` for a `return` at the end of a body, except before an inferred variant, which needs it; `LongForm` for `f(name: name)`, `Ok(())` and `f() T => { .. }`. Both have a safe fix and are warnings at every strictness level. `type A = B` and `const N: T = e` are `RustSpelling`. Left to `AGENTS.md` and `sol fmt`: `x = x + 1`, `== true`, `if (c)`, several `T::` blocks of one type.
- **O171** *Provided impls (2.9, 5.14, 5.15, 5.26):* an `impl` of another trait inside a trait gives it to every type that implements the outer one; it is a supertrait too, and counts as written at the type's impl, for the orphan rule as well. A named impl of the type wins over it, it wins over the implicit one; two sources are `OverlappingImpl`. `TraitCycle`. `overflowingAdd` gives an `Overflowing<T>` instead of `(T, bool)`, which did not say on which side. Rejected: a blanket impl for this, because no type could then write its own; a partial impl that the type finishes.
- **O172** *Questions found while implementing (2.7, 5.1, 5.15, 5.21):* `E.VARIANTS` and `Tag<E>.VARIANTS` are a `&'static [..]E`; not an `[N]E`, which would be copied and needs a `&` to be passed as a slice. C types convert to and from floats with `tryFrom` and `lossy`. `tryFrom` with a float is `Some` only for an exact value. `Debug` of text escapes control and bidirectional characters, so that output cannot hide or change anything in a terminal; other characters outside ASCII stay readable.
- **O173** *Casts of `char` (5.15):* out to an integer that holds `0x10FFFF`, in from a `u8`; every other one is `LossyCast` with `tryFrom`, and `u8.lossy(c)` for the low bits. No `char.lossy`: its result could be an invalid `char`. Rejected: only `tryFrom` from a `u8`, which would always be `Some` and so not catch a byte of UTF-8 taken for a character.
- **O174** *`Sink.writeChar` (5.1):* a provided method that goes through `write`, so a sink of a user's own needs `write` only; the console and `StringBuilder` have their own. Rejected: a required method, which every sink would have to write, with the encoding to UTF-8 in it.
- **O175** *Contradictions cleared (a review of the whole grammar):* no rule changes meaning; where two places disagreed, the later decision wins and the other place now says the same.
  An unsafe impl is `Type::impl unsafe Trait` (as `impl const`); a return type that needs `+` is a type parameter with both bounds, not an alias; `Type.` is the cast as a function value, `This.()` or `This.(x)` by the expected arity (O14);
  `Static` is only the `Sync` forms of `OnceCell` and `Lazy`; 5.20 follows 5.22 and 5.39 (no `async { }` blocks, no library executor, `Order` as a defaulted parameter); the coercion sites of 5.15 and 5.18 are one list;
  a closure never coerces to `extern "C" Fn`; `void *` is `PtrMut<CVoid>` also for callback contexts (O68); `int`, `uint` and the 128-bit integers are not C-compatible; variadic promotions go to `CInt` (C promotes to `int`);
  5.30 no longer lists variant access as a panic (O130); `it` is also bound in the `else` of a limited loop (O153). Examples fixed: `Res` always has two arguments, `match` examples are exhaustive, `.Rect(w:, h:)`, `.clone()` is `.copy`,
  `for x limit` (not `for { x } limit`), and others. The productions now admit what the prose already allowed: variant blocks in `postfix`, jumps as arm bodies, generator array casts, one-line `extern "C"` blocks with `,`,
  `import .net`, `T: 'static`, the default cast `This.()`, generics and `where` on methods in blocks, casts and impls in method blocks, labeled blocks in section 6 rule 1, and `crate` / `extern` as a type start.
- **O176** *A line that starts with `<` (1.2):* it starts a new statement or item (a cast `<&str>.(x)` or a head with generics in front), not a continuation; a comparison breaks after its `<`. Rejected: keeping `<` binary-only, which would make such casts and file-level generic impl heads need parentheses or a blank construct.
- **O177** *Contracts and strictness levels wait (sections 10, 12):* both proposals are put off until the compiler in sol runs; then they are decided with that compiler as the first large program to try them on. `implies` (C4) is reserved now, as `async` is (1), so accepting section 10 later breaks no program; the other words of both proposals are contextual or tokens that are faults today, so they reserve nothing. Until then the samples use neither: `testSolang/tally` is plain sol with capabilities (section 11, still on the way to `std.fs`), and its version with contracts and levels is kept, frozen, as the hidden `testSolang/.tally-contracts`. Rejected: deciding them at v0, which nothing in v0 or the compiler in sol needs; dropping `implies` until then, which would make taking section 10 up a breaking change.
- **O178** *Capabilities (section 11), accepted in part:* there is no ambient file system, network, process, environment variables, standard input, clock or randomness; `main(sys System)` receives them and a function uses only what it is handed (K1). Ambient: the arguments (`std.env.args()`), printing and the output streams, allocation, panics, `exit`, threads and tasks; environment variables can carry secrets, so they are `Env`. Each capability is one concrete type of `std` with a private backend, the operating system or a test backend; tests take `System` or single capabilities and steer the test backends through `TestControl` (an in-memory `Fs`, a clock that moves when told, a seeded `Rng`), and `Net` and `Process` need `#[real(..)]` (`NoTestBackend`). `Process` is documented as everything: a started program is outside the model. `System.ambient()` needs `[capabilities] self = ["ambient"]` in every crate, `bin` crates included (K7 reversed: no package of a program reaches the system unless the crate asks). Dropped: the `holds` marker (K3), as the tools show what a function can reach. Waiting: narrowing below a whole capability (`Dir`, `readOnly`, `net.only`), until paths can be kept inside a folder by the operating system on every target; grants of escape hatches, until dependencies exist, and then for dependencies only; the `build.sol` sandbox, until `build.sol` exists. Rejected: ambient `std.fs` first with capabilities later, which would break every program that reads a file; a capability trait that user code implements, which makes a fake `Fs` from a dependency a forged one; narrowing by checking path text, which a symlink defeats.
- **O179** *Five questions from the implementation (5.25, 1, 5.15, 5.4, 5.14):* (1) an `AutoCopy` value is captured like any other, borrowed unless the closure is `move`, so a closure never reads a stale value and changing `x` while a closure that reads it lives is `BorrowConflict`; rejected: copying on a read and borrowing on a write, which let one added line change what a closure sees. (2) `t.0.1` splits the FLOAT token into two indexes, as Rust does; `ChainedTupleIndex` goes. (3) `char.(65)` stays `LossyCast` (the literal is an `int`), with `char.(65u8)` as its fix; there is no cast between `char` and a float in either direction, `tryFrom` included (`NoCast`): go through an integer. (4) The arms of a `match` (and the branches of an `if`) give one type also where its value is not used; an arm drops a value with `;` or the existing `_ := expr`; rejected: discarding the value of a `match` that is a statement, and a second spelling `_ = expr`. (5) `&T` and `&mut T` have `PartialEq`, `Eq`, `Hash`, `PartialOrd` and `Ord` by their pointee when `T` has them, as in Rust, so the implicit impl of a type with a `&T` child needs no rule of its own.
- **O180** *Six questions from updating the samples (2, 5.26, 5.15, 5.18, 5.8, PRELUDE):* (1) test files form a layer above their package: they see the package, the package never sees their items, so a test helper never makes a local of normal code a `ShadowedName`; a test item with a package item's name is `DuplicateItem` on the test item. (2) A field and a method may share a name, as in Rust; `FieldMethodClash` goes; `x.f()` is always the method, a closure in a field is called as `(x.f)()`, and `x.f()` on a field alone is `FieldNotMethod`. (3) `str` and `&str` compare in both directions (`PartialEq<Right>` impls in `std`); `assertEq` and `assertNe` are `<L: PartialEq<R> + Debug, R: Debug = L>`. (4) A defaulted type parameter that nothing decides takes its default before the literal defaults, as `==` does through `Right = This`, so `assertEq(xs.len(), 3)` stays a `uint` compare. (5) A method that object safety already takes out of the vtable has `where This: Sized` implied; `UnsizedByValue` is left for one that would stay in, and such a trait stays usable as `dyn`; rejected: Rust's all-or-nothing rule, which would undo O59's per-method model. (6) `unreachable(message impl Display = ..)` takes an optional message. (7) `.Some{..}` / `.Ok{..}` whose block does not fit the chain is `UseMapForm`, with the fix `->Some{..}`.
- **O181** *Methods of every slice (2.3, 5.26):* the methods every array type shares are written once, on `[..]T`, as Rust's `impl<T> [T]`: `array_prefix` gains `..`, and method lookup tries the `[..]T` an array type holds after `T`, `&T` and `&mut T`; what needs the owner stays on `[dyn]T`. A method block with generics in front is `std`'s alone (`ForeignInherent` elsewhere; O52 meant impls and method blocks both); a block on an array of a crate's own concrete element stays allowed. `<T> T::{..}` as a method block is `BlanketInherent` everywhere, `std` included: a bare parameter heads only an impl. Rejected: the methods on each array type (four copies), and a `Slice<T>` trait (to be in scope for `contains`).
- **O182** *Printing stays in the prelude (PRELUDE 7):* `print`, `println`, `eprintln` and `dbg` are prelude names, as in Rust, and ambient (O178): no `System` and no import. Rejected: `import std.io.println` to show printing in a file's imports, and a lint on a `pub` library function that prints.
- **O183** *serde is a crate of its own (SERDE.md):* `Serialize`, `Deserialize` and the rest of SERDE.md are the crate `serde`, outside `std` and the prelude, as in Rust; it implements its traits for the `std` types itself, and a type opts in with an import and `impl(Serialize, Deserialize) {}`. SERDE.md is its draft, parked with its open questions until the compiler in sol has dependencies. Rejected: a package `std.serde`, which the frozen `std` would carry, and the traits in the prelude.
- **O184** *`AutoCopy` is `AutoClone` (5.14, 5.16):* the marker of a type whose moves copy its bits is `AutoClone`, with `Clone` as its supertrait as in Rust (`trait AutoClone: Clone {}`), so `impl AutoClone {}` on a type that is not `Clone` is `BoundNotMet`; `DropAutoCopy` is `DropAutoClone`. `Clone` keeps its name, so both sol names mean what the Rust ones do, and `.copy` stays the one surface of both. Rejected: `Clone` renamed to `Copy` to match `.copy`, which would make sol's `Copy` Rust's `Clone`; `.copy` renamed to `.clone`, which reads badly for making an owned `str` (`"end".copy`).
- **O185** *Rust names that did not fit (9, 5.24, PRELUDE):* `CStr` is the owned C string and `&CStr` borrows one, as `str` and `&str`; `CStr..` ends at its NUL, so `&CStr` is one pointer and stays FFI-safe, and `c".."` is a `&'static CStr`. `CString` is gone. `VecMap` is `DenseMap` (`DenseMapIndex`), as sol has no `Vec`; `BTreeMap` and `BTreeSet` are `SortedMap` and `SortedSet`, as `Map` and `Set` do not name their hashing either. `Display` provides `displayStr(&this) str`, which says where the text comes from and keeps it apart from the cast `str.(x)`; `Fs.readToString` is `readToStr`. Kept: `Static` and the two meanings of `dyn`. Rejected: `IndexMap`, which in Rust is an insertion-ordered hash map; `toStr()`, which does not say that it is `Display`; a two-word `&CStr` like `&str`, which C cannot take.
- **O186** *`Path` is owned (PRELUDE, `std.path`):* `Path` is the owned path and `&Path` borrows one, as `str` and `&str` and, since O185, `CStr` and `&CStr`; a path is built with `PathBuilder`, as text is with `StringBuilder`. `PathBuf` is gone. Rejected: Rust's borrowed `Path` and owned `PathBuf`, the split sol dropped for `str`.
- **O187** *Shared mutable aliases (5.20):* `RcMut<T> := Rc<RefCell<T>>` in `std.cell`, `ArcMut<T> := Arc<Mutex<T>>` and `ArcRw<T> := Arc<RwLock<T>>` in `std.sync` are plain aliases, so `.copy`, `lock()`, `borrowMut()` and the rest of both types still work and a function that takes `Arc<Mutex<T>>` takes an `ArcMut<T>`. Each has the cast `This.(value T)`, written on the alias, which `std` may do as it owns `Rc` and `Arc` (O148): `ArcMut.(0)`. Rejected: types of their own, which would repeat the API of `Arc` and need a cast to reach it; a cast from `impl Into<Mutex<T>>`, whose `T` cannot be inferred from `ArcMut.(0)` and which, being a blanket `From`, would overlap the other casts of `Arc`.
- **O188** *References to owners (3.3, 5.15):* for a fixed-length owner (`[]E`, `str`, `CStr`, `Path` and `distinct` types over one) a concrete `&O` is the view (`&str` is `&str..`, `&[]T` is `[&]T`), `&mut O` is a reference to the owner that can replace it, and `&mut O..` is the mutable view; in generic code `&T` and `&mut T` are references to the owner, which coerce to the view. So `replace(&mut text, ..)`, `IndexMut` of a `[dyn]str` and a generic `*slot = value` replace the string, and `Ptr.from(&x)` points at a `T`. Growable owners (`[dyn]E`, `StringBuilder`) are themselves behind `&` too, for the capacity. `T..` reads as the contents of a `T`, and is `T` for a non-owner, so `Map.get(key &K..)` takes a literal for a `str` key; an impl on a fixed-length owner is also one for `O..`, since its `&this` is the view, so the two hash alike; for a growable owner the impl has to agree with that of `[..]E`, unchecked. A view where the owner is needed is `ViewNotOwner`. Rejected: `&str` as the reference to the owner and `&str..` for every text parameter, since a literal has no owner; a generic `&T` that is the view, which made `Ptr.from(&x)` point at bytes as if at a box; `Ptr.from` on `&mut` only, and an `OwnedRef<T>`, which would spread to every function that holds a `&T`; a name `StrView` for `str..`; a fault on a hand-written `Hash` of an owner.
- **O189** *`pub mut` fields (2.6):* `mut` alone on a field makes it assignable wherever it is readable, so `pub mut x int` can be assigned by other crates, which nothing allowed before; `mut(crate)` stays for the crate. Assigning implies reading: `mut(crate)` also makes the field readable in the crate, so a field is never assignable where it cannot be read (the example `mut(crate) value int` was write-only outside its package). A visibility `mut` already gives is the warning `RedundantVisibility` (`pub(crate) mut(crate)`). Rejected: fields assignable by default and narrowed with `mut(this)` / `mut(crate)`, since forgetting the narrowing lets every crate break an invariant without a fault; the spelling `pub mut(pub)`, which repeats `pub`.

**Open, to discuss later:**

Decided: O1 to O189. The sample crate `testSolang` (a calculator: lexer, Pratt parser, evaluator; never compiled) exercises the core; what it raised is decided in O137 to O139.

- Contracts, laws and property tests (C1 to C16) are a proposal in section 10, not yet decided; put off until the compiler in sol runs (O177).
- Strictness levels (S1 to S20: an opt-in default plus `careful` and `critical` as bundles of restrictions, the overflow operators `+% +| +? /? %?`, `Finite` iterators, `#[recursionLimit]`) are a proposal in section 12, not yet decided; put off until the compiler in sol runs (O177).
- **Later, once the language is more mature:** write one compact reference page meant for an AI agent's context window (the whole language on a few pages: syntax by example, the Rust-to-sol differences, the fault names), with code samples for code agents to learn from. It teaches the core (sections 1 to 9, S20) and names the advanced parts in a line each, for example: sol has Zig's wrapping `+%` and saturating `+|` operators plus a checked `+?` giving `?T`, also offered by fault hints. The `testSolang` crates (`sol`, `gol`, `tally`) are the seed of those samples; they must compile and pass first. Sol has no training data, so this page and the samples stand in for it.
- New questions go here.


---

## 10. Proposal: contracts, laws and property tests (not decided)

**Status: a proposal, not part of the grammar, put off until the compiler in sol runs (O177).** Nothing in sections 1 to 9 depends on it but the reserved word `implies` (1), and no O number is given until it is accepted; the draft decisions are numbered C1 to C16.
The hidden sample crate `testSolang/.tally-contracts` (a double-entry ledger, frozen on 2026-12-30) uses all of it; what it raised is C11 to C16.
It came out of a discussion on making sol easier to write and check for AI agents: an agent states what a function should do in a form the machine checks, and the same
statement is reused by every rung of a testing ladder.

| rung | what | status |
|-----:|------|--------|
| 1 | example tests: `#[test]`, doc tests | decided (2, 5.11) |
| 2 | snapshot tests: `assertSnapshot(x)`, `sol test --update` rewrites the expected value in the source | tooling, open |
| 3 | property tests: `#[property]` with generated parameters | this section |
| 4 | contracts: `requires`, `ensures`, `invariant`, trait `law`s | this section |
| 5 | bounded checking: `sol check --bounded` tries every input up to a size | tooling, open |
| 6 | proofs: `sol prove` exports a function and its contracts as Lean goals (sol lowers to Rust; Aeneas translates safe Rust to Lean); the proofs live in `proofs/*.lean`, sol gets no proof syntax | tooling, open |

### 10.1 Purity is `const`

There is no `pure` keyword. A `const` function is already deterministic and sandboxed (5.29: no IO, no threads, no `unsafe`, no randomness, no clock) and may allocate,
so `const` is the purity marker. Methods of `Cell`, `RefCell`, atomics and `Mutex` are not `const`.

- **Impls** say they are const, as today: `Point::impl const Ord {..}` (2.3). An implicit impl (5.14) is const when the impls of all its fields are.
- **Bounds** may demand it: `T: const Ord`. New in `bound`: `[ 'const' ] type`.
- The trait declaration is never marked: whether an impl is const is the impl's choice.
- **Closures.** A closure is `const`-callable when its body only calls `const` functions and captures nothing by `&mut`; that is checked where it is passed to a `const Fn` bound, so `xs.iter().any(Fn{p => p.contains(d)})` works in a contract. The prelude makes iterator adaptors and the read and local-mutation methods of `[dyn]T`, `str`, `Map` and `Set` `const`.
- **Spreading.** Every query a contract uses must be `const`, and so must what those call (in `testSolang/.tally-contracts`, eleven methods, one of them `&mut this`). The lint `CouldBeConst` flags a `pub` function whose body would pass as `const`, so an agent gets the hint before the contract fails to compile.

### 10.2 Function contracts

```
function    = [attribute*] [vis] [modifier] IDENT [generics_def] '(' params ')' [type] [where_clause] contract* body
contract    = 'requires' [ '.' 'debug' ] expr | 'ensures' expr      // `requires`, `ensures` are contextual: special only here
```

The same `contract*` goes before the body of `method`, `method_in_block` and `method_sig_or_default` (a required trait method may have contracts and no body).

- **Clauses** come after the `where_clause`, one per line; terminator rule 5 (1.2) extends to them: `requires` and `ensures` may start the next line. Several clauses are joined with `&&`.
- **Block body.** A function with contracts must have a block body (`ContractNeedsBlock`); `add(a int) int requires a < 10 => a + 1` is rejected, the clause and an expression body would run together.
- **Pure.** A contract may only call `const` functions (`ContractNotConst`). A trait method called in a contract needs a `const` impl; the contract **implies** that bound:
  `sort<T: Ord>(xs &mut [dyn]T) ensures xs.isSorted()` has the bound `T: const Ord` without writing it, and a caller with a non-const `Ord` gets `NotConstImpl` naming the contract.
- **`result`** names the return value inside `ensures` (contextual, like `it`). Outside `ensures` it is an ordinary name; a parameter named `result` in a function with `ensures` is `ShadowedName`.
- **`old(e)`** in `ensures` evaluates `e` when the function is entered and keeps the value. `e` may be anything `Clone` (implied `const Clone`); `old` outside `ensures` is `OldOutsideEnsures`.
- **`implies`** is a new binary-only operator (a reserved word, like `is`) with the lowest precedence of the boolean operators: a new level between 0 (ranges) and 1 (`||`),
  right-associative, usable in any expression. A line may start with it (rule 3 of 1.2). `a implies b` is `!a || b` and **short-circuits** like `||`: the right side is evaluated only when the left is true, so `result is Some(m) implies m.cents == a + b` never computes an overflowing `a + b`. Names bound by an `is` pattern on the left are in scope on the right, as with `&&`.
- **A contract that panics** (`xs[i]` out of range inside an `ensures`) is a contract failure, reported like a false contract.
- **Contracts inside contracts are checked.** A function called while a contract is evaluated has its own contracts checked too (unlike Eiffel), so a bad value is caught by the first contract that touches it. To end recursion, a function's contracts are not checked again while one of its own contracts is being evaluated (`contains` whose `ensures` calls `contains` runs that inner call unchecked).

```
ok   binarySearch<T: Ord>(xs &[]T, key &T) ?uint
         requires.debug xs.isSorted()
         ensures result is Some(i) implies xs[i] == *key
     { .. }
ok   sort<T: Ord>(xs &mut [dyn]T)
         ensures xs.isSorted()
         ensures xs.isPermutationOf(old(xs))
     { .. }
ok   pub parse(text &str) Res<Value, JsonError>
         requires text.len() < 1 << 30
     { .. }
err  inc(a int) int requires a < 10 => a + 1                 // ContractNeedsBlock
err  log(x int) int ensures logged(x) { x }                   // ContractNotConst: `logged` is not const
err  sum(xs &[]int) int requires old(xs.len()) > 0 { .. }     // OldOutsideEnsures
```

### 10.3 When contracts run

| build | checked |
|-------|---------|
| `sol test` (and property tests) | every contract, also those that use `old` and `invariant.test` |
| debug | every contract that does not use `old`, except `invariant.test` |
| release | only `requires` on `pub` functions; `requires.debug`, `ensures` and `invariant` are off |

`requires` guards a caller, so a public one stays on in release; `ensures` and `invariant` check the function's own code, which the tests already exercised.
`requires.debug` is the escape hatch for a precondition that costs more than the function (`isSorted` on an O(log n) search). A failed contract panics with the clause, its location and, for a `requires`, the caller's location (5.34).
The optimizer never assumes a contract.

### 10.4 Type invariants

```
struct      = [vis] 'struct' IDENT [generics_def] [ view_def ] '(' sep(field, ',') ')' invariant* [ '::' method_block_body ]
invariant   = 'invariant' [ '.' 'test' ] expr                  // contextual; may start the next line
```

```
ok   struct SortedVec<T: Ord>(items [dyn]T)
         invariant items.isSorted()
     ::{ pub len(&this) uint => this.items.len() }
ok   struct Ledger(balances Map<AccountId, Totals>, entries [dyn]Entry)
         invariant grandTotal(&balances).isZero()
         invariant.test balances == replay(&entries)      // O(entries): only under `sol test`
```

After `invariant` clauses, terminator rule 5 (1.2) lets the trailing `::` of a method block start the next line, so a type with an invariant keeps the usual `)::{ .. }` shape.

- The expression sees the fields by name and follows the rules of 10.2 (const only, implied bounds). Invariants exist on structs and enums of sol only, not in gol (GOL.md).
- **When.** The fields of a type with an invariant can only be assigned in their own package (O132; such a field cannot be `mut(crate)` or `pub mut`), so the invariant is checked when control leaves the package: at the end of each `pub` function or method
  of the defining package that built the value or held a `&mut` to it. Private helpers may break it in between.
  A trait impl method counts as `pub` here: control leaves the package through it (`Arbitrary`, `Combine`, `Display` impls).
- **No leaks.** A `pub` function of the defining package may not return a `&mut` into a field the invariant reads (`InvariantLeak`); a `&` is fine.
- **No literals from outside.** A struct literal of a type with an invariant is allowed only in its defining package (`InvariantLiteral`), whatever the fields' visibility: control never enters the package for a literal, so nothing would check it. Other code builds the value through a constructor, as a limited type is built only through `tryFrom`.
- **`invariant.test`** is checked only under `sol test`, like a contract that uses `old`: for an invariant that costs more than the methods it guards (replaying a ledger's history at the end of every `post` makes n posts O(n²) in a debug build).

```
err  SortedVec<T>::pub itemsMut(&mut this) &mut [dyn]T => &mut this.items     // InvariantLeak
err  backwards := Period(start: 9, end: 1)        // in another package: InvariantLiteral (`Period` has `invariant start < end`), use `Period.make(9, 1)`
ok   SortedVec<T>::pub items(&this) &[]T => &this.items
```

### 10.5 Trait contracts and laws

```
trait_item  = method_sig_or_default | assoc_const | 'type' IDENT [ ':' bound ('+' bound)* ] | law     // 2.9 plus `law`
law         = 'law' IDENT '(' params ')' block                // contextual inside a trait
```

- **Inherited.** An impl of a trait method keeps the trait's `requires` and `ensures`. It may add `ensures`; adding a `requires` is `ImplStrengthensRequires`.
- **Laws** relate several calls or values. A law's parameters are generated (10.6) and its body may use `assert*` (O49 makes them test-only; a law is compiled only in test builds).
  `sol test` runs every law against every impl in the crate, and against the impls of other crates' traits for this crate's types.

```
ok   trait Ord: Eq {
         cmp(&this, other &This) Ordering
         law transitive(a This, b This, c This) {
             assert((a <= b && b <= c) implies a <= c)
         }
     }
ok   trait Stack<T> {
         push(&mut this, x T)
             ensures this.len() == old(this.len()) + 1
     }
```

A law over a **partial** operation states where it holds. With checked sums `combine(&this, other &This) ?This` is associative only where both groupings fit (`(MAX + 1) + -1` overflows, `MAX + (1 + -1)` does not), so the law reads `(left is Some(_) && right is Some(_)) implies left == right`; a saturating sum would break it outright.

The prelude would ship laws for `Eq` (reflexive, symmetric, transitive), `Ord` (total order, agrees with `Eq`), `Hash` (equal values hash equal), `Clone` (the clone equals the original)
and `Display`/`FromStr` (round trip, where both exist). They would go in PRELUDE.md once this is accepted.

### 10.6 Property tests

```
ok   #[property]
     insertKeepsSorted(v SortedVec<int>, x int) {
         v.insert(x)                  // the contracts and the invariant are the assertions
     }
```

- A `#[property]` function in a test file takes parameters; the harness calls it with generated values (default 100 cases, `#[property(cases: 1000)]`), shrinks a failing case
  to a small one and prints the seed; `sol test --seed n` replays it.
- **Generators** come from `Arbitrary`. Its implicit impl (5.14) fills fields at random for plain types; for a type with an invariant and for a limited type (2.10) it builds
  values through the type's `pub` constructors and `&mut` methods in a random sequence, so every value is valid by construction. A type with neither has no generator (`NoGenerator`). A hand-written `Arbitrary` impl overrides both.
- **Size.** Generated collections and integers grow with the case number up to a size, default 100 (`#[property(maxSize: 1000)]`): an integer is in `-size..=size` unless the type's range is smaller, a `[dyn]T` has at most `size` elements. A limited type is generated in its whole range; give it a real bound (`u32 limit 1..=1000`, not `1..`) when the code allocates per unit.
- **`requires` filters.** A generated input that fails the tested function's `requires` is skipped; more than a cap (default 1000 skips per test) fails the test with `TooManyRejects`.
  Building through the `pub` API counts too: a constructor that returns `None` or `Err` is a reject. `TooManyRejects` names the type whose constructor or `requires` rejected most and suggests a hand-written `Arbitrary` (a balanced `Entry` almost never comes out of random lines).
- `sol test` also fuzzes every function with contracts that all its parameter types can generate, unless marked `#[noFuzz]`.

### 10.7 Faults

| fault | when |
|-------|------|
| `ContractNeedsBlock` | a function with contracts has an expression body |
| `ContractNotConst` | a contract calls a non-`const` function |
| `NotConstImpl` | a type used for `T` has a non-const impl of a trait a `const` bound (written or implied) demands |
| `OldOutsideEnsures` | `old(..)` outside an `ensures` |
| `InvariantLeak` | a `pub` function returns `&mut` into a field an invariant reads |
| `InvariantLiteral` | a struct literal of a type with an invariant outside its defining package |
| `CouldBeConst` | (lint) a `pub` function whose body would pass as `const` |
| `ImplStrengthensRequires` | a trait impl adds a `requires` |
| `NoGenerator` | a property test or law needs a value of a type with no `Arbitrary` |
| `TooManyRejects` | (test failure) too many generated inputs failed a `requires` |

### 10.8 Draft decisions

- **C1** Purity is `const`; no `pure` keyword (10.1).
- **C2** `const` on impls and on bounds (`T: const Ord`), never on the trait; a contract implies the `const` bounds it needs (10.1, 10.2).
- **C3** `requires`, `requires.debug`, `ensures` clauses after the `where_clause`; `result`; a block body is required (10.2).
- **C4** `implies`, a reserved binary operator between ranges and `||`, right-associative (10.2).
- **C5** `old(e)` for anything `Clone`; contracts that use `old` run only under `sol test` (10.2, 10.3).
- **C6** Release keeps only `pub` `requires`; a panicking contract is a contract failure; the optimizer never assumes a contract (10.3).
- **C7** `invariant` on sol types, checked when control leaves the defining package; `InvariantLeak`; not in gol (10.4).
- **C8** Trait method contracts are inherited; an impl may add `ensures`, not `requires` (10.5).
- **C9** `law` items in traits, run by `sol test` against every impl; the prelude ships laws for its core traits (10.5).
- **C10** `#[property]` tests; `Arbitrary` built through the `pub` API for invariant and limited types, hand-written impls override; `requires` filters with a cap (10.6).
- **C11** *From `testSolang/.tally-contracts`:* a struct literal of a type with an invariant only in its own package (`InvariantLiteral`); trait impl methods count as `pub` for the invariant check (10.4).
- **C12** Contracts are checked while another contract is evaluated, except a function's own contracts inside its own contract (10.2).
- **C13** `const` closures (checked at the `const Fn` bound), a `const` prelude for iterators and collections, and the lint `CouldBeConst` (10.1).
- **C14** `invariant.test` for invariants that cost more than the methods they guard; after `invariant` clauses the trailing `::` may start the next line (10.4).
- **C15** Generators have a size (default 100, `#[property(maxSize: ..)]`); a failing constructor is a reject; `TooManyRejects` names the type and suggests a hand-written `Arbitrary` (10.6).
- **C16** `implies` short-circuits; laws over partial operations guard with `implies` (10.2, 10.5).

---

## 11. Capabilities (accepted in part, O178)

**Status: the parts not marked [waits] are part of the language (O178).** What waits: narrowing below a whole capability (11.2), the grants
of escape hatches to dependencies (11.4, until dependencies exist) and the `build.sol` sandbox (11.4, until `build.sol` exists). The `holds`
marker of the first draft is gone: the tools show what a function can reach (11.3). The draft decisions K1 to K10 and what became of them are in 11.8.
The question it answers: when an AI agent (or a dependency) writes a function, what can that function touch? The answer is in the signature,
and the language guarantees it without a new kind of type rule. The sample crate `testSolang/tally` is its test bed.

### 11.1 Capabilities are values

There is no ambient file system, network, process, environment variables, standard input, clock or randomness. `main` receives them,
and a function can only use what it is handed:

```
pub main(sys System) Res<none, IoError> {
    for path in args().iter().skip(1) {                 // the arguments are ambient
        text := sys.fs.readToStr(path)?
        println(f"{path}: {text.lines().count()} lines")
    }
    Ok
}

save(fs &Fs, report &Report) Res<none, IoError> { .. }  // without an `&Fs` a function cannot touch a file
parse(text &str) Res<Line, LineFault> { .. }            // no capability in the signature: touches nothing
```

- **Kinds.** `System` (prelude) has one field per kind: `fs Fs`, `net Net`, `process Process`, `env Env` (environment variables and the current
  folder), `stdin Stdin`, `clock Clock`, `rng Rng`. The kind names `fs net process env stdin clock rng` are what tools and `#[real(..)]` (11.5) use.
- **Ambient, needing nothing:** the program's arguments (`std.env.args()`), `print`, `println`, `eprintln` and the output streams, `dbg`,
  allocation, `panic`, `std.process.exit`, threads, `task` and `spawn`. The arguments are what the program was given, not authority over the
  world. Environment variables are not: they can carry secrets, so they are `Env`.
- **`Process` is everything.** A program that is started is outside sol: it reaches every file, the network and the environment, whatever its
  caller was handed. Read `&Process` as the whole `System`; the docs and the tools (11.3) say so.
- **One type per kind, with a private backend.** Each capability is one concrete type of `std`; which backend it runs on (the operating system,
  or a test backend, 11.5) is private to `std`. Code that takes an `&Fs` works with both, and no other crate can make one or add a backend.
- **No forging.** Capability types are marked `#[capability(kind)]` (an attribute only the std crates may use, `CapabilityAttribute` elsewhere).
  They have no public constructor, no `Default`, no `Arbitrary`, no base cast and no `Deserialize`. They may be `Clone`: copying a right shares
  it, it does not create a new one. Code that uses `unsafe` or `extern "C"` can reach the operating system directly and is outside the model.
- **`main`** is `main()` or `main(sys System)`, each optionally returning `Res<none, E>` (5.19). A program whose `main` takes no `System` touches
  nothing beyond the ambient list.
- **`const`** functions cannot take or reach a capability (5.29 already has no IO, clock or randomness), so `const` stays "touches nothing".

### 11.2 Narrowing [waits]

A capability handing out a smaller one (`fs.dir(path) Dir` that cannot leave its folder, `dir.readOnly()`, `net.only(host)`, `env.only(["HOME"])`)
waits. Keeping a path inside a folder is only a guarantee when the operating system enforces it (opening relative to a folder handle with
symlinks kept inside, as `openat` with `RESOLVE_BENEATH` on Linux, and other means on Windows and macOS); a check of the path text is
defeated by a symlink. Until that is built for every target, the smallest file capability is the whole `Fs`.

### 11.3 What a function can reach

Nothing is written on functions or types. `sol doc`, hover and `sol check --json` show for every function what its parameters and `this` can
reach, looking through the fields of their types (`save: fs`, `run: process (everything)`). A generic type reaches what its arguments
reach (`[dyn]Fs` reaches `fs`).

- **Closures and `dyn` stay opaque.** A field or parameter of type `Fn(..)` or `dyn Trait` counts as reaching nothing: whoever passes a closure
  grants what it captured, which is the object-capability model. The tools mark such parameters "opaque".
- A marker on types (`holds fs`, written and checked on `pub` types) was in the first draft and is dropped (O178): the tools compute the same
  without it. It comes back only if review without tools turns out to need it.

### 11.4 Ambient access and the escape hatches

- **`ambient`** is asked for in `Sol.toml`: `[capabilities] self = ["ambient"]` lets the crate call `System.ambient() System` anywhere, for
  scripts. Without it the call is `MissingGrant`. No crate has it by default, `bin` crates included: a program that touches more than the ambient list takes `main(sys System)`.
  Ambient code uses the same types, so a script that drops the line changes only where its `System` comes from.
- **Grants for dependencies [waits until dependencies exist].** In safe sol code authority follows the values, so a dependency cannot
  reach the network unless it is handed a `&Net`. What it can do without being handed anything are the escape hatches, and the root crate's
  `Sol.toml` grants them per dependency:

  | hatch | what it allows |
  |-------|----------------|
  | `unsafe` | `unsafe` blocks and functions (5.12): forge a capability, call the OS directly |
  | `ffi` | `extern "C"` blocks (5.21) |
  | `rust` | Rust crates (5.44): Rust has ambient `std::fs` and `std::net` |
  | `build` | a `build.sol` script |
  | `ambient` | `System.ambient()` |

  ```toml
  [dependencies]
  json   = "1.0"                                       # safe sol only: no grant needed
  zstd   = { version = "0.4", allow = ["ffi"] }
  sqlite = { version = "2", allow = ["ffi", "build"] }

  [grants]
  cc = ["build"]                                       # an indirect dependency (through sqlite) gets its grant here
  ```

  A dependency in the build graph that uses a hatch without its grant is `MissingGrant`, naming the crate, the hatch, the first use and the
  dependency path. A crate's own `unsafe`, `extern "C"`, Rust crates and `build.sol` need no grant: the person who writes them is the one
  who would grant them.
- **The `build.sol` sandbox [waits until `build.sol` exists].** A build script runs sandboxed: it reads its own crate folder (read only), writes
  only its output folder, sees only `SOL_*` environment variables and has no network. It may run the tools its `Sol.toml` lists
  (`[build] tools = ["cc"]`), which inherit the sandbox. Anything wider is a separate grant: `build-net`, `build-fs`.

### 11.5 Tests

- A `#[test]` or `#[bench]` function may take `sys System`, single capabilities (`fs Fs`, `clock Clock`, ..), and `ctl &mut TestControl` (`std.test`).
  The harness hands each test a fresh `System` on **test backends**:
  - `fs`: an empty file system in memory, its own per test; no real file is touched;
  - `clock`: starts at a fixed time and moves only when the test calls `ctl.advance(d)` or sleeps on the test runtime;
  - `rng`: seeded; the seed is printed, and `sol test --seed n` replays it;
  - `stdin`: empty until `ctl.setStdin(text)`;
  - `env`: no variables until `ctl.setVar(name, value)`.
- `net` and `process` have no test backend. A test that takes one, or a `System` it uses them from, needs `#[real(net)]` or `#[real(process)]`
  and then gets the real one (`NoTestBackend` otherwise). `#[real(fs)]`, `#[real(clock)]` and the others give a real backend where a test wants it.
- With the test clock and seeded randomness, async tests on the test runtime replay exactly from the seed.

```
ok   #[test]
     sessionExpires(sys System, ctl &mut TestControl) {
         mut store := Store.open(&sys.fs).Err{panic}
         store.login("ann", &sys.clock)
         ctl.advance(31.min())
         assert(!store.isLoggedIn("ann", &sys.clock))
     }
err  #[test]
     fetchesTheHomePage(net Net) { .. }                  // NoTestBackend: write `#[real(net)]`
```

### 11.6 gol

gol has the same model and the same types, and the same rule for `ambient`: a gol `bin` crate asks for it in `Sol.toml` like a sol one.

### 11.7 Faults

| fault | when |
|-------|------|
| `MissingGrant` | `System.ambient()` in a crate without `ambient`; [waits] a dependency uses a hatch without its grant |
| `CapabilityAttribute` | `#[capability(..)]` outside the std crates |
| `NoTestBackend` | a test takes `Net` or `Process` (or uses them from its `System`) without `#[real(..)]` |
| `BuildSandbox` | [waits] (build failure) a build script touched something outside its sandbox |

### 11.8 The draft decisions and O178

- **K1** Capabilities are values, no ambient IO, no forging: **accepted** (O178), with arguments ambient and `stdin` and environment variables
  as capabilities; narrowing **waits** (11.2).
- **K2** Ambient printing, allocation, panics, threads and tasks: **accepted**, with the arguments and `exit` added.
- **K3** `holds` on types: **dropped** (11.3).
- **K4** Closures and `dyn` stay opaque: **accepted**.
- **K5** Nothing written on functions, tools show the reach: **accepted**, and now also for types.
- **K6** Grants for the escape hatches: **waits** until dependencies exist, and then for dependencies only.
- **K7** `ambient` by default in `bin` crates: **reversed**; `ambient` is asked for in `Sol.toml` by every crate (11.4).
- **K8** The `build.sol` sandbox: **waits** until `build.sol` exists.
- **K9** Test backends: **accepted** in the form of 11.5 (backends of the one type and a `TestControl`, not types like `FakeClock`).
- **K10** gol shares the model: **accepted**.

---

## 12. Proposal: strictness levels (not decided)

**Status: a proposal, not part of the grammar, put off until the compiler in sol runs (O177).** Nothing in sections 1 to 11 depends on it; the draft decisions are numbered S1 to S20.
The hidden sample crate `testSolang/.tally-contracts` (frozen on 2026-12-30) has packages at every level; what it raised is S13 to S19.

**Core and advanced (S20).** Strictness is opt-in. A crate whose `Sol.toml` has no `[strict]` is plain sol: it never meets a level name, a `#![strict]` line, a restriction fault
or a need for the overflow operators. Sections 1 to 9 are the core and teach only that; sections 10 to 12 are the advanced chapter, for crates that ask for more.
The overflow operators are ordinary syntax at every level, but a newcomer meets them only through hints (12.4), when they are useful.
A crate picks how much the compiler rejects: from scripts that want no friction to code that must never hang, never overflow silently and
never panic by surprise (embedded, finance, or code written by an AI agent that a person has to trust). The overflow operators of 12.4 are new
syntax for every level and could be accepted on their own.

### 12.1 The rule: a level only rejects

- **A level never changes what code means.** `a + b` means the same at every level; a strict level may reject it, never make it saturate.
  A program valid at a strict level is valid at every lower one, with the same behaviour.
- **A level applies to the crate's own source**, like a lint. A `critical` crate can use a library at the default; the dependency keeps its own level, and `sol audit` shows it.
  There is one language, never a dialect.
- **Levels are bundles of restrictions.** A restriction is a named check that rejects code (most are lints promoted to errors). A crate takes a level and may **add** restrictions, never remove one,
  so a level name always guarantees at least its bundle.
- Rust-spelling faults (O142) and every other fault of sections 1 to 9 are errors at every level; levels only add.
- **Crate-wide restrictions.** A restriction that checks `Sol.toml` itself (`releaseOverflowPanics` checks the profiles) applies to the whole crate as soon as any package has it: profiles belong to the crate, so one `careful` package makes every release build panic on overflow.

### 12.2 Setting the level

```toml
[strict]
level = "careful"                      # careful | critical; without `[strict]` the crate is at the default
add = ["noUnboundedLoop"]              # restrictions on top of the level, never fewer
exceptions = false                     # optional: no `#[allow]` anywhere in this crate
```

`Sol.toml` holds only the crate's floor. A package above it is set **in its files**, so the level is on the first line of the file you read:

```
#![strict(critical)]                   // money/money.sol
#![restrict(noAlloc)]                  // optional: restrictions on top of the level, never fewer
```

- **Every file of a package states the package's level.** The package's level is the strictest one any of its non-test files states, with every restriction any of them adds;
  a non-test file that states less (or nothing) is `MissingStrictness`, and `sol fix` adds the line (a safe fix). So a file added later cannot silently drop to the crate's floor.
- **Sub-packages** have at least their parent's level: a file in `money/fx/` states `critical` or more (`MissingStrictness` otherwise).
- Below the crate's floor is `LowerStrictness`. A package at the floor writes nothing.
- **Test and bench files** (`test_*.sol`, `bench_*.sol`, `tests/`) are checked at the default, whatever their package's level: assertions panic by design,
  and `.Err{panic}` and `a[i]` belong in tests. A test file may raise itself with `#![strict(..)]`.
- **Exceptions** are written where they apply and need a reason: `#[allow(UnboundedLoop, reason: "the server's accept loop")]` on an item or a statement.
  Without a reason it is `AllowWithoutReason`. `sol audit` lists every exception with its reason and location, and the docs show the count ("critical, 3 exceptions").
  With `exceptions = false` in `Sol.toml`, any `#[allow]` of a restriction is `AllowForbidden`: the level then holds without exception.
- **The default has no name.** It is what a crate without `[strict]` gets, sol and gol alike: every fault of sections 1 to 9, lints as warnings, no restriction. There is nothing to write to ask for it, so nothing to learn.

### 12.3 The levels

| restriction | rejects | default | `careful` | `critical` |
|---|---|:-:|:-:|:-:|
| lints (`RustStyleName`, `LeftoverDbg`, ..) | what each lint flags; `CouldBeConst` (S17), `SeparateImports` (O169), `RedundantReturn` and `LongForm` (O170) stay warnings at every level | warn | error | error |
| `noHiddenPanic` | `a[i]` (use `.get(i)`), `todo()`, `unreachable()` and `.Err{panic}` / `.None{ panic(..) }` without a message, `/` and `%` by a divisor not proved non-zero (use `/?` `%?`, 12.4) | | ✓ | ✓ |
| `releaseOverflowPanics` | a profile with `overflow = "wrap"`: every profile must have `overflow = "panic"`, so release never wraps silently | | ✓ | ✓ |
| `noLossyCast` | `T.lossy(x)` (an exception with a reason allows one) | | ✓ | ✓ |
| `explicitOverflow` | `+ - *` on integers that the rules of 12.4 cannot prove; use `+% +\| +?` | | | ✓ |
| `noUnboundedLoop` | `for { }`, `for cond { }` and `for x in it` over an iterator that is not `Finite`, without `limit` (12.5) | | | ✓ |
| `recursionLimit` | a recursive cycle without `#[recursionLimit(n)]` (12.6) | | | ✓ |
| `contracts` | a `pub` function with neither `requires` nor `ensures` nor a property test or law that covers it (12.7); a `const` function with an expression body is its own specification and is exempt (section 10; only if section 10 is accepted) | | | ✓ |

Not in any level, added by hand: `noAlloc` (embedded; `level = "core"` covers most of it), `noRecursion` (NASA's rule: no recursive cycle at all).
`unsafe` in a dependency is already behind a grant (section 11).

### 12.4 Overflow operators and the proving rules

```
binop      += '+%' | '-%' | '*%'        // wrapping: the low bits, as `wrappingAdd`
            | '+|' | '-|' | '*|'        // saturating: clamps to MIN / MAX, as `saturatingAdd`
            | '+?' | '-?' | '*?'        // checked: `?T`, `None` on overflow, as `checkedAdd`
            | '/?' | '%?'               // checked: `?T`, `None` for a zero divisor and for `MIN / -1`, as `checkedDiv`
assign_op  += '+%=' | '-%=' | '*%=' | '+|=' | '-|=' | '*|='      // no `+?=`: the result is an `?T`
```

- **New tokens**, lexed by maximal munch. None of them can be read another way: `%`, `|` and `?` have no prefix form in expressions, so `a +% b`, `a +| b` and `a +? b` never mean
  `a + %b`, `a + |b` or `a + ?b`. (An always-panicking `+!` was ruled out: `a +!b` already means `a + (!b)`.)
- **Precedence** is that of the base operator (`+%` is level 8 with `+`, `*|` level 9 with `*`). They are binary-only, so a line may start with them (1.2, rule 3).
- **Integers only**, both operands of one type as for `+`. A checked result is an `?T` and is not an operand again: `a +? b +? c` is a type mismatch; write `(a +? b)? +? c`.
- **Traits:** `WrappingAdd`, `SaturatingAdd`, `CheckedAdd` of 5.15 (and `Sub`, `Mul`; `CheckedDiv`, `CheckedRem`), implemented for the integer primitives; a user type may implement them.
- **Found through hints, not taught up front** (S20). A crate at the default never needs these operators, so the core docs leave them out. Two places point to them:
  the overflow panic names them (`attempt to add with overflow; use +% to wrap, +| to saturate, +? to check`), and under `explicitOverflow` the fault `UnprovenOverflow`
  carries `+?` as a suggested fix (O142's fix kinds) and names `+%` and `+|`. The agent reference states them in one line: Zig's wrapping and saturating operators, plus the checked `+?`.
- **In contracts** the same rules hold: a plain `+` in an `ensures` is `UnprovenOverflow` under `explicitOverflow`. The checked operators read well there: `ensures result.Some{it.cents} == this.cents +? other.cents` compares two `?T` and needs no `implies`.

```
ok   hash = hash *% 31 +% u64.(c)
ok   level := volume +| step
ok   total := (a +? b)?
ok   counter +%= 1
err  x := a +? b +? c                 // `?T +? T`: type mismatch
```

**Proving rules** for `explicitOverflow`. A plain `+ - *` passes when one of these rules shows it cannot overflow. The rules look at one expression and the types of its operands,
never at the code around it, so the same program passes or fails with every compiler version; extending the list is a language change.

1. **Constants.** Both operands are literals or `const` values: the compiler computes it (`ConstOverflow` if it does overflow).
2. **Known ranges.** Each operand has a range from its type or its form, and the result range fits the type. Ranges come from: a literal or constant; the base cast of a limited
   type (`u8.(p)` with `p Percent` is `0..=100`); a widening cast (`u16.(b)` with `b u8` is `0..=255`); `x % k` and `x & k` for a constant `k`; a `bool` cast. So `u16.(a) + u16.(b)` for two `u8`, and `u8.(p) + u8.(q)` for two `Percent`, pass.
3. **Loop index plus one.** `i + 1` where `i` is the index of `for i in 0..n`, `for i in 0..=n - 1` or `for i, x in xs`: `i < n`, so `i + 1 <= n` fits.
4. **Length plus a constant.** `xs.len() + k` for a constant `k <= int.MAX`: a length never exceeds `int.MAX` (allocations are limited to it), so the sum fits in `uint`.

Everything else needs `+% +| +?` or an exception. `-` is only proved by rules 1 and 2 (an index minus one can be below zero).

**Divisors** for `noHiddenPanic`: `a / b` and `a % b` pass when rule 1 or 2 gives `b` a range without zero (and, for a signed type, without `-1` or `a` without `MIN`): `total / i64.(u32.(parts))` with `parts` of type `u32 limit 1..=1000` passes. Otherwise use `/?` / `%?` or `checkedDiv` (`UnprovenDivisor`).

**Open:** a guard does not count. `if i < extra { each + 1 }` cannot use what the `if` says about `each`, so such code writes `(each +? 1).None{ unreachable("..") }`. A fifth rule for `x + 1` inside `if x < y { }` would cover the most common case without flow analysis; not decided.

### 12.5 `Finite` iterators

```
pub trait Finite: Iterator {}          // prelude; a marker: this iterator ends
```

- Arrays, slices, ranges with an end, `Map`, `Set`, `str` (chars, bytes, lines) and `Deque` iterate as `Finite`.
- Adaptors pass it on: `map`, `filter`, `enumerate`, `skip`, `rev`, `peekable` keep it; `chain`, `zip` (either side) and `flatMap` keep it when their inputs are; **`take(n)` makes any iterator finite**.
  `repeat`, `successors`, `fromFn`, `cycle` and unbounded ranges (`0..`) are not.
- A user's iterator implements `Finite` as a promise. It is a safe trait: a false promise only makes a loop run longer, never undefined behaviour.
- Under `noUnboundedLoop`, `for x in it` needs `it: Finite` or a `limit` (`for line in lines() limit 10_000 { .. } else { .. }`; past the limit the loop runs its `else`, 5.5).

### 12.6 `#[recursionLimit(n)]`

- A **recursive cycle** is a set of functions of the crate that call each other directly (the call graph's strongly connected parts). Calls through `Fn` values, `dyn` and trait objects
  are not seen, as for capabilities (section 11): they stay opaque.
- Under the `recursionLimit` restriction every function in a cycle carries `#[recursionLimit(n)]` (`MissingRecursionLimit`); all functions of one cycle state the same `n` (`RecursionLimitMismatch`).
- The depth is counted per cycle and per thread or task. Past `n` the call panics with `RecursionLimit`, naming the cycle and `n`. The attribute states that panic, so `noHiddenPanic` allows it.
- The attribute works at every level; the restriction only makes it required.

```
ok   #[recursionLimit(256)]
     eval(e &Expr&) f64 => match e { .Num(n) => *n, .Neg(x) => -eval(x), .. }
err  depth(t &Tree) uint => 1 + t.children.iter().map(Fn{c => depth(c)}).max().None{0}     // under `critical`: MissingRecursionLimit, and the `+` is UnprovenOverflow (use `+?` or `+|`)
```

### 12.7 Covering a function without a contract

Under `contracts`, a `pub` function may have its specification elsewhere:

- a `#[property(covers: name)]` test (`name` is a path to the function) or a `law` of a trait the function implements covers it;
- a `const` function with an expression body is exempt: `pub const isZero(&this) bool => this.cents == 0` is its own specification, and a contract would only repeat it.

```
ok   #[property(covers: crate.hash.fingerprint)]
     equalEntriesHashEqual(e Entry) { assertEq(fingerprint(&e), fingerprint(&e.copy)) }
```

A cover names a function that exists (`UnknownCover`); `sol audit` lists which functions are covered by what.

### 12.8 Faults

| fault | when |
|-------|------|
| `UnprovenOverflow` | `explicitOverflow`: a plain `+ - *` no rule proves |
| `UnboundedLoop` | `noUnboundedLoop`: a loop without `limit` over no `Finite` iterator |
| `MissingRecursionLimit`, `RecursionLimitMismatch` | `recursionLimit`: a cycle without the attribute, or with different limits |
| `HiddenPanic` | `noHiddenPanic`: `a[i]`, `todo()`, a panic without a message |
| `UnprovenDivisor` | `noHiddenPanic`: `/` or `%` by a divisor not proved non-zero |
| `LossyCast` | `noLossyCast`: `T.lossy(x)` |
| `ReleaseWraps` | `releaseOverflowPanics`: a profile with `overflow = "wrap"` |
| `MissingContract` | `contracts`: a `pub` function without `requires`, `ensures` or a cover (12.7) |
| `UnknownCover` | `#[property(covers: x)]` where `x` is no function |
| `LowerStrictness` | a file states a level below the crate's floor |
| `MissingStrictness` | a non-test file states less than its package's (or parent package's) level or restrictions; `sol fix` adds the line |
| `AllowWithoutReason`, `AllowForbidden` | an `#[allow]` without `reason`, or any `#[allow]` with `exceptions = false` |
| `ConstOverflow` | a constant expression overflows (at every level) |
| `RecursionLimit` | (panic) a recursive cycle went deeper than its limit |

### 12.9 Draft decisions

- **S1** A level only rejects, never changes meaning, and applies to the crate's own source (12.1).
- **S2** Levels are bundles of restrictions; a crate may add restrictions, never remove one (12.1, 12.2).
- **S3** Files and packages may only raise the level above the crate's floor (`LowerStrictness`) (12.2).
- **S4** Exceptions are `#[allow(X, reason: "..")]`, listed by `sol audit`; `exceptions = false` in `Sol.toml` forbids them (12.2).
- **S5** Two named levels, `careful` and `critical`, with the bundles of 12.3, above an unnamed default (no restriction, lints warn) that sol and gol share. *Was four levels: `relaxed` and `standard` had the same bundle, so they merged into the default.*
- **S6** Overflow operators `+% -% *%` (wrap), `+| -| *|` (saturate), `+? -? *? /? %?` (checked, `?T`), with compound `+%=` and `+|=` (12.4, `/?` `%?` from S16).
- **S7** `explicitOverflow` rejects a plain operator unless one of four fixed proving rules applies; no flow analysis (12.4).
- **S8** `releaseOverflowPanics` instead of a level that makes `+` panic: the profile setting carries the meaning, the level only requires it (12.3).
- **S9** `Finite` marker trait; `take(n)` makes an iterator finite; a non-`Finite` loop needs `limit` under `noUnboundedLoop` (12.5).
- **S10** `#[recursionLimit(n)]` on every function of a recursive cycle; past it, a `RecursionLimit` panic (12.6).
- **S11** Calls through closures and `dyn` stay opaque to the cycle check, as to capabilities (12.6).
- **S12** `contracts` is part of `critical` only if section 10 is accepted (12.3).
- **S13** *From `testSolang/.tally-contracts`:* every non-test file of a package states the package's level with `#![strict(..)]`, so the level is visible where the code is; the package's level is the strictest any file states, and a file that states less is `MissingStrictness` (safe fix). `Sol.toml` holds only the crate's floor, so it does not grow with the packages (12.2).
- **S14** Test and bench files are checked at the default (12.2).
- **S15** `contracts` is satisfied by a contract, a `#[property(covers: ..)]` test or a trait `law`; `const` functions with an expression body are exempt (12.7).
- **S16** `noHiddenPanic` covers `/` and `%`: the divisor must be proved non-zero, or the code uses the checked operators `/?` `%?` (12.4).
- **S17** `CouldBeConst` stays a warning at every level: with `const` allowing allocation and `&mut this`, an error would make nearly every function `const` (12.3).
- **S18** A restriction that checks `Sol.toml` (`releaseOverflowPanics`) applies to the whole crate once any package has it (12.1).
- **S19** Contracts follow `explicitOverflow` like other code; the checked operators are the way to state sums in them (12.4).
- **S20** Strictness is opt-in: a crate without `[strict]` is plain sol and never meets section 12. Sections 1 to 9 are the core the docs and the agent reference teach first; sections 10 to 12 are an advanced chapter. The overflow operators are reached through the hints of 12.4 (Apple-style: a simple core, advanced features where they are asked for).
