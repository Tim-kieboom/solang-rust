# AST and package plan (v1)

Multi-file support is part of the AST from the start. This document records the
design decisions and what is deliberately left out of v1. The rules themselves live in
GRAMMAR.md (section 2 "Packages", 2.1, 5.43); this file is about the AST shape and the passes.

## Packages

- `src/` itself is the root package (`src/lib.sol` or `src/main.sol`, PROJECT.md 1).
- A folder under `src/` that contains `.sol` files is a package. Nested folders are
  nested packages. There is no `mod` item and no inline module.
- Files in one package share a single package-level namespace (Go model). Declaration
  order across files does not matter. Files of one folder never import each other.
- `import` is only the `use` half of Rust's `mod` + `use`. The folder structure
  provides the `mod` half.
- **Packages have no visibility** (O109): every package can be named from anywhere, also from
  other crates. Only items carry visibility.
- Test files (`test_*.sol`, everything under `tests/`) belong to their package but are only
  parsed in test builds (GRAMMAR section 2, "Test files").

## Import syntax

| Form | Meaning |
|------|---------|
| `import crate.net.test` | path from the crate root |
| `import .net.test` | path from a child of the current package |
| `import utils.net` | external crate: the first segment is the dependency name from `Sol.toml` |
| `import crate.net.test as t` | alias |
| `import crate.net.{a, b as c}` | group |
| `import crate.{net, net.{a, inner.{b}}}` | nested group: the package `net` itself, its item `a`, the item `b` of its child `inner` |
| `import crate.net.*` | glob: every item of the package the importing file can see |
| `pub import .detail.{Parser}` | re-export, with the visibility of the import (may widen, O109) |
| `import ( crate.a`↵`crate.b )` | item list: a newline separates paths (GRAMMAR 1.2 rule 6) |

Rules:

- A segment followed by a dot is always a package. The last segment is an item, or a package when
  nothing follows it (`import crate.net` binds the package `net`).
- **`PackageItemClash`**: inside one package a child package and an item may not have the same name, so a
  segment is never both. (This replaces the old "item wins, use `.this`" rule; `crate.net.this` is gone, O101.)
- `crate` and `this` are reserved words, so a local package can never shadow an
  external crate. There is no `super`: the parent is reached by its full `crate.` path.
- An import binds a name in the importing file only, never in the package (a `pub(crate)` or `pub`
  import is a re-export and adds a path for other packages).
- If an imported name (or alias) clashes with a package-level declaration or another
  import in the same file, it is an error. Fix it with `as`.
- In expressions, types and patterns a full path needs no import: `crate.net.connect()`,
  `crate.this.child.f()`, `extern.utils.f()` (GRAMMAR 5.43). A bare identifier is never a package.

## Visibility

- Items have three levels (O132): no modifier = **the package**, `pub(crate)` = the crate, `pub` = everyone.
  There is no file level: splitting a package into files never changes visibility.
- Fields are assignable in the declaring package; `mut(crate)` widens that to the crate. `pub` on a field is for reading only (O70).
- A re-export has the visibility of the import, never narrows the item, and needs the importing file to
  see the item (O109).

## AST shape

```text
Package { id: PackageId, crate_id: CrateId, files: Vec<File> }   // flat list of files
File    { id: FileId, imports: Vec<Import>, items: Vec<Item> }
Import  { visibility: Visibility, root: ImportRoot, segments: Vec<Ident>, target: ImportTarget, alias: Option<Ident>, span }
ImportRoot   = Crate | Child | External(Ident)                  // `crate.`, `.`, a dependency name
ImportTarget = Path | Glob | Group(Vec<GroupItem>)               // `a.b`, `a.b.*`, `a.b.{..}`
GroupItem    = { segments: Vec<Ident>, target: ImportTarget, alias: Option<Ident> }   // groups nest
Visibility   = Package | PubCrate | Pub                         // O132
Item    { visibility: Visibility, ... }
```

- An `import ( .. )` list is several `Import`s in the AST; the parentheses leave no trace.
- The AST stores paths only. It holds no resolved references and never mentions `src/`.
- A package holds no parent link in v1.

**Differences from the code today** (`sol_ast/ast/src/import.rs`), for the implementation session:
`ImportTarget::Items` still has `this: bool` (removed by O101; collect's walker and printer read it),
`ImportRoot::Local { up }` keeps an up-hop count for a form that will not come (no relative parent paths),
group items are flat (`ImportItem { name, alias }`), so nested groups `crate.{a, a.{f}}` cannot be
represented yet, and `Visibility` still has `Private` (file) and `PubThis` (both become `Package`, O132).

## Passes

1. **Driver** (`crates/compiler`, `parse_crate`, separate from the parser). Parses **every** `.sol`
   file of `src/` (and the test files in test builds); a folder is a package. Packages are found by
   walking the folders, not by following imports. The tokenizer and parser do no I/O.
2. **Collect** builds the `DefMap`: packages, items per package and namespace, imports as written.
   It reports `DuplicateItem` and `PackageItemClash` (compiler-pipeline-plan.md, "Collect and `DefMap`").
3. **Resolve.** Resolves imports **lazily per name** against the finished `DefMap` and memoizes the answer;
   package import cycles are allowed, a lookup that reaches itself is `ImportCycle`, mutual glob
   re-exports are a fixpoint. It reports:
   - name clashes (`AmbiguousName` between globs, `ShadowedName`),
   - visibility violations (`PrivateItem`), `DoubleExport` (lint),
   - unknown packages, items and crates (`UnknownPackage`, `UnknownItem`, `UnknownCrate`).
4. **Type checker.** Rejects item-level cycles, such as `struct` types that contain
   each other by value, and `const` initialisers that depend on each other (`ConstCycle`).

## Cut from v1

- **Folder case as package visibility** (`Net/` public, `net/` private). It ties
  filesystem naming to semantics and is undefined for scripts without letter case.
  Not revisited: packages have no visibility at all (O109).
- **Relative parent paths** (`./.net`, `super`). Not planned: the parent package is reached by its
  full `crate.` path or an import (GRAMMAR 5.43).
- **External crates and dependency lookup.** Slice 1 knows only `std` and the crate being compiled;
  `Sol.toml` dependencies (sol and Rust crates, PROJECT.md 1, GRAMMAR 5.44) come later.

## Tokenizer

`import`, `as`, `pub`, `crate`, `this`, `extern` are keywords and reserved in every position (GRAMMAR 1).

## First step

Done: the `ast` types, `parse_crate`, collect (`sol_ast/collect`) and a first resolve (`sol_ast/resolve`) exist.
The plan continues in compiler-pipeline-plan.md.
