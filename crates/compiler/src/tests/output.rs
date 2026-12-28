//! How `print` and its kin write (`std.io`): a line at a time, and all of it when the system takes only a part.

use std::io::{self, Write};

use interpreter::RunError;

use super::printing::compiled;

/// A stream that remembers each write, and takes at most `most` bytes of one.
struct Stream {
    most: usize,
    writes: Vec<String>,
}

impl Write for Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let taken = &bytes[..bytes.len().min(self.most)];
        self.writes
            .push(String::from_utf8_lossy(taken).into_owned());
        Ok(taken.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// What a run of `source` writes to standard output and to the error stream, each write on its own.
#[track_caller]
pub(super) fn writes(source: &str, most: usize) -> (Vec<String>, Vec<String>) {
    let (compiler, krate) = compiled(source);
    assert!(
        compiler.faults().is_empty(),
        "{:?}\n{source}",
        compiler.faults()
    );
    let stream = || Stream {
        most,
        writes: Vec::new(),
    };
    let (mut output, mut errors) = (stream(), stream());
    let result = compiler
        .run_main(krate, &mut output, &mut errors)
        .expect("a `main`");
    assert!(
        matches!(result, Ok(_) | Err(RunError::Panicked)),
        "{result:?}\n{source}"
    );
    (output.writes, errors.writes)
}

const PARTS: &str = "struct Point(x int, y int)\nPoint::impl Display fmt(&this, f &mut Formatter&) Res<none, FmtError> {\n    f.write(\"(\")?\n    this.x.fmt(f)?\n    f.write(\", \")?\n    this.y.fmt(f)?\n    f.write(\")\")\n}\n";

#[test]
fn a_line_is_one_write() {
    let source = format!(
        "import std.fmt.{{Formatter, FmtError}}\n{PARTS}pub main() {{\n    println(\"hello world\")\n    println(Point(x: 12, y: -345))\n    print(7)\n    eprintln(Point(x: 1, y: 2))\n}}"
    );
    let (output, errors) = writes(&source, usize::MAX);
    assert_eq!(output, ["hello world\n", "(12, -345)\n", "7"]);
    assert_eq!(errors, ["(1, 2)\n"]);
}

#[test]
fn an_empty_text_is_not_written() {
    let (output, _) = writes("pub main() {\n    print(\"\")\n}", usize::MAX);
    assert_eq!(output, [""; 0]);
}

#[test]
fn what_the_system_does_not_take_is_written_again() {
    let (output, errors) = writes(
        "pub main() {\n    println(\"hello world\")\n    eprintln(12345)\n}",
        4,
    );
    assert_eq!(output, ["hell", "o wo", "rld\n"]);
    assert_eq!(errors, ["1234", "5\n"]);
}

/// The buffer holds 256 bytes.
#[test]
fn a_text_that_does_not_fit_is_written_whole_and_in_order() {
    for length in [254, 255, 256, 257, 600] {
        let text: String = (0..length)
            .map(|at| char::from(b'a' + (at % 26) as u8))
            .collect();
        let source = format!("pub main() {{\n    println(\"{text}\")\n    println(\"end\")\n}}");
        for most in [usize::MAX, 100] {
            let (output, _) = writes(&source, most);
            assert_eq!(
                output.concat(),
                format!("{text}\nend\n"),
                "{length}, {most}"
            );
        }
    }
}

#[test]
fn a_stream_that_takes_nothing_ends_the_text() {
    let (output, _) = writes("pub main() {\n    println(\"hello\")\n}", 0);
    assert_eq!(output, [""]);
}

#[test]
fn what_was_formatted_before_a_panic_is_written() {
    let source = "import std.fmt.{Formatter, FmtError}\nstruct Bad(x int)\nBad::impl Display fmt(&this, f &mut Formatter&) Res<none, FmtError> {\n    f.write(\"before\")?\n    panic(\"stop\")\n}\npub main() {\n    println(Bad(x: 1))\n}";
    let (output, errors) = writes(source, usize::MAX);
    assert_eq!(output, ["before"]);
    assert_eq!(errors, ["stop\n"]);
}
