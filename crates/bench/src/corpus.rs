//! The generated part of the corpus (benchmark plan, step 2): one shape for each known way the compiler grows
//! faster than its input, written at the sizes n, 2n and 4n into `bench/generated/`, which is not committed.

use std::fmt::Write;
use std::io;
use std::path::{Path, PathBuf};

/// The sizes each shape is written at, as multiples of its n.
pub const MULTIPLES: [usize; 3] = [1, 2, 4];

/// A shape of program, and the n it is written for.
#[derive(Debug, Clone, Copy)]
pub struct Shape {
    pub name: &'static str,
    /// what it guards, for the table
    pub about: &'static str,
    pub n: usize,
    write: fn(usize) -> String,
}

impl Shape {
    /// The program at size `size`.
    pub fn source(&self, size: usize) -> String {
        (self.write)(size)
    }

    /// The name of the package of the shape at `multiple` times its n.
    pub fn package(&self, multiple: usize) -> String {
        format!("{}-{multiple}n", self.name)
    }
}

/// Every shape, each with an n that compiles in well under a second in a release build.
pub const SHAPES: [Shape; 7] = [
    Shape {
        name: "functions",
        about: "many small functions",
        n: 100,
        write: functions,
    },
    Shape {
        name: "long-body",
        about: "one long body (B6)",
        n: 50,
        write: long_body,
    },
    Shape {
        name: "impls",
        about: "many impls of one trait (Y6)",
        n: 50,
        write: impls,
    },
    Shape {
        name: "const-for",
        about: "nested `const for` (Y6)",
        n: 4,
        write: const_for,
    },
    Shape {
        name: "templates",
        about: "templates that call each other (N3)",
        n: 4,
        write: templates,
    },
    Shape {
        name: "generic-depth",
        about: "deep nesting of generic types",
        n: 8,
        write: generic_depth,
    },
    Shape {
        name: "drops",
        about: "many types that need drops (N4)",
        n: 25,
        write: drops,
    },
];

/// Writes every shape at every multiple into `folder`, each as a package `<shape>-<k>n/src/main.sol`, and gives
/// the folders of the packages, by shape.
pub fn generate(folder: &Path, scale: usize) -> io::Result<Vec<(Shape, Vec<PathBuf>)>> {
    SHAPES
        .iter()
        .map(|shape| {
            let packages = MULTIPLES
                .iter()
                .map(|&multiple| {
                    let package = folder.join(shape.package(multiple));
                    let source = shape.source(shape.n * scale * multiple);
                    std::fs::create_dir_all(package.join("src"))?;
                    std::fs::write(package.join("src").join("main.sol"), source)?;
                    Ok(package)
                })
                .collect::<io::Result<_>>()?;
            Ok((*shape, packages))
        })
        .collect()
}

/// `main` with `body`, after `items`.
fn program(items: &str, body: &str) -> String {
    format!("{items}\npub main() {{\n{body}}}\n")
}

/// `n` functions, each called once from `main`.
fn functions(n: usize) -> String {
    let (mut items, mut body) = (String::new(), String::from("    mut total := 0\n"));
    for i in 0..n {
        writeln!(items, "add{i}(x int) int => x + {i}").unwrap();
        writeln!(body, "    total += add{i}(1)").unwrap();
    }
    body.push_str("    println(total)\n");
    program(&items, &body)
}

/// `main` as one long body: `n` locals, each from the one before, and a branch after every fourth.
fn long_body(n: usize) -> String {
    let mut body = String::from("    mut x0 := 0\n");
    for i in 1..n {
        writeln!(body, "    mut x{i} := x{} + 1", i - 1).unwrap();
        if i % 4 == 0 {
            writeln!(body, "    if x{i} > 1000 {{\n        x{i} = 0\n    }}").unwrap();
        }
    }
    writeln!(body, "    println(x{})", n - 1).unwrap();
    program("", &body)
}

/// `n` structs, each with its impl of one trait, each called from `main`.
fn impls(n: usize) -> String {
    let mut items = String::from("trait Count {\n    count(&this) int\n}\n");
    let mut body = String::from("    mut total := 0\n");
    for i in 0..n {
        writeln!(items, "struct S{i}(v int)").unwrap();
        writeln!(items, "S{i}::impl Count count(&this) int => this.v + {i}").unwrap();
        writeln!(body, "    total += S{i}(v: 1).count()").unwrap();
    }
    body.push_str("    println(total)\n");
    program(&items, &body)
}

/// A `const for` of `n` turns around one of 8: `8n` copies of its body.
fn const_for(n: usize) -> String {
    let body = format!(
        "    mut total := 0\n    const for i in 0..{n} {{\n        const for j in 0..8 {{\n            total += i * j\n        }}\n    }}\n    println(total)\n"
    );
    program("", &body)
}

/// A chain of `n` templates, each calling the next from a `const if` on its type parameter, so that each is
/// typed for its instance, a round each.
fn templates(n: usize) -> String {
    let mut items = format!("t{n}<T>() &'static str => T.type.name()\n");
    for i in (0..n).rev() {
        let next = i + 1;
        writeln!(
            items,
            "t{i}<T>() &'static str => const if sizeOf<T>() > 0 {{ t{next}<T>() }} else {{ \"none\" }}"
        )
        .unwrap();
    }
    program(&items, "    println(t0<u8>())\n")
}

/// A generic function called on a generic struct nested `n` deep: an instance of each for each depth.
fn generic_depth(n: usize) -> String {
    let items = "struct Wrap<T>(value T)\nsame<T>(x T) T => x\n";
    let value = (0..n).fold("1".to_owned(), |inner, _| format!("Wrap(value: {inner})"));
    program(items, &format!("    w := same({value})\n"))
}

/// `n` structs, each holding the one before and a `[dyn]int`, the first with its own `Drop`.
fn drops(n: usize) -> String {
    let mut items =
        String::from("struct D0(v [dyn]int)\nD0::impl Drop drop(&mut this) { this.v.push(0) }\n");
    let mut body = String::from("    d0 := D0(v: [dyn]int.())\n");
    for i in 1..n {
        let before = i - 1;
        writeln!(items, "struct D{i}(inner D{before}, v [dyn]int)").unwrap();
        writeln!(body, "    d{i} := D{i}(inner: d{before}, v: [dyn]int.())").unwrap();
    }
    program(&items, &body)
}
