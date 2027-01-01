//! `main(sys System)` and the real file system behind it (GRAMMAR 11.1).

mod common;

use common::{program, sol};

const WRITES_AND_READS: &str = "import (\n    std.io.IoError\n)\n\npub main(sys System) Res<none, IoError> {\n    sys.fs.write(\"note.txt\".copy, \"kept\".copy)?\n    println(sys.fs.readToStr(\"note.txt\")?)\n    println(sys.fs.readToStr(\"nowhere\")?)\n    Ok\n}\n";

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

const READS_VARIABLES: &str = "import (\n    std.env.Env\n)\n\npub main(sys System) {\n    show(&sys.env, \"SOL_TEST_SET\")\n    show(&sys.env, \"SOL_TEST_EMPTY\")\n    show(&sys.env, \"SOL_TEST_UNSET\")\n    show(&sys.env, \"A=B\")\n}\n\nshow(env &Env, name &str) {\n    match env.var(name) {\n        Some(value) => println(f\"{name}: '{value}'\"),\n        None => println(f\"{name}: not set\"),\n    }\n}\n";

fn reads_the_environment(name: &str, arguments: &[&str]) {
    let folder = program(name, READS_VARIABLES);

    let ran = common::ran(
        std::process::Command::new(env!("CARGO_BIN_EXE_sol"))
            .args(arguments)
            .current_dir(&folder)
            .env("SOL_TEST_SET", "kept")
            .env("SOL_TEST_EMPTY", "")
            .env_remove("SOL_TEST_UNSET"),
    );

    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    for line in [
        "SOL_TEST_SET: 'kept'",
        "SOL_TEST_EMPTY: ''",
        "SOL_TEST_UNSET: not set",
        "A=B: not set",
    ] {
        assert!(
            ran.output.contains(line),
            "{line}\n{}{}",
            ran.output,
            ran.errors
        );
    }
}

#[test]
fn a_program_that_is_interpreted_reads_variables() {
    reads_the_environment("env_interpreted", &["run", "--interpret"]);
}

#[cfg(feature = "llvm")]
#[test]
fn a_built_program_reads_variables() {
    reads_the_environment("env_built", &["run"]);
}

const STARTS_PROGRAMS: &str = "import (\n    std.process.{Command, Process}\n)\n\npub main(sys System) {\n    shell(&sys.process, \"printf '%s' \\\"$1\\\"; printf oops >&2; exit 3\")\n    shell(&sys.process, \"yes | head -c 70000; yes | head -c 80000 >&2\")\n    missing := Command(program: \"sol-no-such-program\".copy, args: [dyn]str.())\n    match sys.process.run(&missing) {\n        Ok(_) => println(\"started\"),\n        Err(error) => println(f\"{error}\"),\n    }\n}\n\nshell(process &Process, script &str) {\n    mut args := [dyn]str.()\n    args.push(\"-c\".copy)\n    args.push(script.copy)\n    args.push(\"sh\".copy)\n    args.push(\"two words\".copy)\n    command := Command(program: \"sh\".copy, args:)\n    match process.run(&command) {\n        Ok(output) => {\n            println(f\"status {output.status}\")\n            if output.stdout.len() < 100 {\n                println(f\"out [{output.stdout}] err [{output.stderr}]\")\n            } else {\n                println(f\"lengths {output.stdout.len()} {output.stderr.len()}\")\n            }\n        }\n        Err(error) => println(f\"{error}\"),\n    }\n}\n";

fn starts_programs(name: &str, arguments: &[&str]) {
    let folder = program(name, STARTS_PROGRAMS);

    let ran = sol(&folder, arguments);

    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    assert_eq!(
        ran.output.lines().collect::<Vec<_>>(),
        [
            "status 3",
            "out [two words] err [oops]",
            "status 0",
            "lengths 70000 80000",
            "no such file",
        ],
        "{}",
        ran.errors
    );
}

#[test]
fn a_program_that_is_interpreted_starts_programs() {
    starts_programs("process_interpreted", &["run", "--interpret"]);
}

#[cfg(feature = "llvm")]
#[test]
fn a_built_program_starts_programs() {
    starts_programs("process_built", &["run"]);
}
