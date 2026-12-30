# The sol project: `Sol.toml` and the `sol` command

What a project looks like on disk and what the command `sol` does with it. The language itself is in [GRAMMAR.md](GRAMMAR.md), which refers
to the sections here by number. Sections marked **[now]** are built first (the steps are in [TODO.md](TODO.md), "The `sol` command");
**[later]** ones only record what GRAMMAR has decided, and get their rules when they are built.

```
myApp/
    Sol.toml
    .gitignore          // `/target`
    src/main.sol        // a program; `src/lib.sol` for a library
    tests/              // optional, read only when tests are (7)
    target/             // written by `sol`, never by hand
```

## 1. `Sol.toml` [now: `[info]`]

```toml
[info]
name = "myApp"
kind = "bin"            # or "lib"
version = "0.1.0"
edition = "2026"
```

All four keys are required.

- **`name`** is how other crates import this one, so it is an identifier (GRAMMAR 1): not a keyword, not `std`, and without `-`. `BadCrateName` suggests one that fits
  (`my-app` to `myApp`).
- **`kind`** is `"bin"` for a program, which needs `src/main.sol` (or `.gol`) with a `pub main` (GRAMMAR 5.19), and `"lib"` for a library, which needs `src/lib.sol`.
  Without that file it is `KindMismatch`.
- **`version`** is `major.minor.patch`.
- **`edition`** is `"2026"`, the only one. Another is `UnsupportedEdition`.

**Finding it.** Every command that works on a project looks for `Sol.toml` in the current folder and then in each one above it, so `sol` works from a subfolder.
`--project <folder>` starts somewhere else. None found is `MissingManifest`, which names `sol init`.

**Nothing is ignored silently.** A key or table that is not listed in this document is `UnknownManifestKey`, with the closest name. One that is listed but not built yet is the
fault `UnsupportedManifestKey`, unless it asks for what `sol` does anyway: an empty `[dependencies]`, or `overflow = "panic"`. A file that is not TOML is `InvalidManifest`. All of them
show the line in `Sol.toml`, as a fault in a `.sol` file does.

**Later tables:** `[dependencies]` (paths first, a registry with `Sol.lock` after that, Rust crates by GRAMMAR 5.44), `[profile]` and `[profile.release]` (`overflow`, `panic`, `lto`, `strip`,
`codegenUnits`, `debugInfo`, `incremental`, `constFuel`, `instantiationDepth`), `[runtime] threads`, `[info] level`, `[strict]` (GRAMMAR 12, put off by O177), `[capabilities] self = ["ambient"]` (GRAMMAR 11.4, O178: the
only entry until dependencies exist) and `[grants]` (with dependencies).

## 2. The commands [now]

| command | does |
|---|---|
| `sol new <folder>` | makes the folder with a project in it; it may not exist yet, or be empty |
| `sol init` | makes a project in the current folder; writes only files that are not there, and fails when there is a `Sol.toml` |
| `sol check` | finds the faults and builds nothing; `--tests` also reads the test files |
| `sol build` | `check`, then the executable `target/debug/<name>`; with `--release` an optimized one in `target/release/` |
| `sol run` | `build`, then starts the executable; what stands after `--` are the arguments of the program |
| `sol clean` | removes `target/` |
| `sol explain <fault>` | what a fault means, with a wrong and a right example |

- **`new` and `init`** take `--lib` for a library (`--bin` is the default) and `--name <name>` when the folder's name is not one a crate can have. They write `Sol.toml`, `.gitignore` and
  a `src/main.sol` that prints `hello, world` (or a `src/lib.sol` with one function), and do not run git.
- **`build` of a library** checks it and says that there is nothing to link. **`run` of a library** is an error that names `kind`.
- **`run --interpret`** runs `main` in the interpreter of the compiler: no LLVM and no linker, but much slower. Arguments for the program are an error there until `std.env` works in it.
- **A `sol` without LLVM** (it is a feature of the Rust crate) has no `build`, and says how to get one that does. Its `run` interprets, and says so in one line.
- **`--release`** optimizes. Until profiles are built, everything else is as in debug: an overflow panics, and `todo()` compiles.
- **Linking** uses `cc`, or what the environment variable `CC` names, until the bundled toolchain (6) replaces both.

**Output.** Standard output belongs to the program. Faults and what `sol` itself has to say (`built target/debug/myApp`) go to the error stream, so `sol run > out.txt` holds what the program printed and
nothing else. Colour is on in a terminal, off when `NO_COLOR` is set, and `--color always|never` decides otherwise.

**Exit status:**

| status | when |
|---|---|
| 0 | it worked; warnings do not change that |
| 1 | a fault in the project, or `sol` could not do its work |
| 2 | the command line is wrong |
| that of the program | `sol run`, once the program has started: 101 after a panic (GRAMMAR 5.30), 128 + n when signal n ended it |

**Later:** `sol test` (7), `sol bench`, `sol fmt`, `sol fix` and `sol check --json` (GRAMMAR 7.1), `sol doc`, `sol audit`, `sol add`.

## 3. Features and conditional compilation [later]

`#[if(..)]` on items and variants (GRAMMAR 2.7).

## 4. Editions [later]

One edition so far. A new one may change syntax; crates of different editions work together.

## 5. Build scripts and embedding [later]

`build.sol`, `[build-dependencies]`, generated packages, `embedStr` and `embedBytes` (O96).

## 6. Targets [later]

`--target`, `[target.<name or condition>]`, `UnsupportedOnTarget` (O97). Until then a project is built for the machine it is built on, which has to be 64-bit x86 Linux.

**The bundled toolchain** (pipeline plan, "Backends, the toolchain and the bootstrap"). `sol` ships with a pinned `clang` and `lld` of the
LLVM version it targets, and a MinGW sysroot for Windows; it compiles IR and links with those, never with what is on `PATH`, so `sol build`
works on a machine with nothing else installed. It finds them next to its own executable (or where `SOL_TOOLCHAIN` names). A toolchain
that is not there is `MissingToolchain`; one of another LLVM version is `ToolchainMismatch`, naming the version found and the one needed.
`CC` and `cc` go when this is built.

## 7. Tests [later]

`sol test`: tests in parallel with captured output, `#[timeout]`, `#[shouldPanic]`, filters, `--list` (O99).

## 8. Decisions

- **T1** `sol run` builds and starts the executable, so that the program that is tested is the one that ships. Rejected: the interpreter by default, which starts sooner but runs slower and hides the real executable.
- **T2** Output goes to `target/debug` and `target/release`. Rejected: `build/`, too close to `build.sol`; `output/`, which the tester uses.
- **T3** The command is a crate of its own with `clap` and `toml`; the compiler does not depend on either and never reads `Sol.toml`: the command reads it and passes on what it says.
- **T4** What `Sol.toml` asks for and `sol` cannot do is a fault, not ignored.
- **T5** `tester` stays, for work on the compiler: printouts of every stage. The command `sol` never writes those.
- **T6** `sol` bundles a pinned `clang`, `lld` and a MinGW sysroot, and a missing or wrong one is a fault (6). Rejected: a `clang` from
  `PATH`, whose version is anyone's guess and which Windows with MinGW often lacks; MSVC's libraries, which cannot be redistributed.
