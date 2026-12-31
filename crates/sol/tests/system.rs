//! `main(sys System)` and the real file system behind it (GRAMMAR 11.1).

mod common;

use common::{program, sol};

const WRITES_AND_READS: &str = "import (\n    std.io.IoError\n)\n\npub main(sys System) Res<none, IoError> {\n    sys.fs.write(\"note.txt\".copy, \"kept\".copy)?\n    println(sys.fs.readToString(\"note.txt\")?)\n    println(sys.fs.readToString(\"nowhere\")?)\n    Ok\n}\n";

fn writes_a_real_file(name: &str, arguments: &[&str]) {
    let folder = program(name, WRITES_AND_READS);

    let ran = sol(&folder, arguments);

    assert_eq!(ran.status, Some(1), "{}", ran.errors);
    assert!(ran.output.contains("kept"), "{}{}", ran.output, ran.errors);
    assert!(ran.errors.contains("no such file"), "{}", ran.errors);
    let written = std::fs::read_to_string(folder.join("note.txt")).expect("a file");
    assert_eq!(written, "kept");
}

#[test]
fn a_program_that_is_interpreted_reaches_files() {
    writes_a_real_file("system_interpreted", &["run", "--interpret"]);
}

#[cfg(feature = "llvm")]
#[test]
fn a_built_program_reaches_files() {
    writes_a_real_file("system_built", &["run"]);
}
