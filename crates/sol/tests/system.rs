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

// a key that prints what its hasher holds when a `Map` or a `Set` hashes it, which shows the seed
const SHOWS_THE_SEED: &str = "import (\n    std.cmp.Hasher\n)\n\nstruct Key(number int)\n\nKey::{\n    impl PartialEq eq(&this, other &Key) bool => this.number == other.number\n    impl Eq {}\n    impl Hash hash(&this, hasher &mut Hasher) {\n        println(f\"hasher {hasher.finish()}\")\n        this.number.hash(hasher)\n    }\n}\n\npub main() {\n    mut map := Map<Key, int>.()\n    map.insert(Key(number: 1), 10)\n    mut set := Set<Key>.()\n    set.insert(Key(number: 2))\n    println(f\"found {map.get(&Key(number: 1)) is Some(..)} {set.contains(&Key(number: 2))}\")\n    mut plain := Hasher.()\n    7.hash(&mut plain)\n    println(f\"plain {plain.finish()}\")\n}\n";

/// What the program prints with `SOL_HASH_SEED` as `seed`.
fn printed_with(folder: &std::path::Path, arguments: &[&str], seed: Option<&str>) -> Vec<String> {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_sol"));
    command.args(arguments).current_dir(folder);
    match seed {
        Some(seed) => command.env("SOL_HASH_SEED", seed),
        None => command.env_remove("SOL_HASH_SEED"),
    };
    let ran = common::ran(&mut command);
    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    ran.output.lines().map(str::to_owned).collect()
}

fn seeds_maps_and_sets(name: &str, arguments: &[&str]) {
    let folder = program(name, SHOWS_THE_SEED);
    let printed = |seed| printed_with(&folder, arguments, seed);

    let one = printed(Some("1"));
    let two = printed(Some("two"));
    let drawn = printed(None);

    assert_eq!(one, printed(Some("1")), "a seed fixes the hashes");
    assert_ne!(one, two, "another seed, other hashes");
    assert_ne!(drawn, printed(None), "without a seed each run draws one");
    for output in [&one, &two, &drawn] {
        assert!(output.contains(&"found true true".to_owned()), "{output:?}");
        // a `Hasher` that the program makes is not seeded
        assert_eq!(output.last(), one.last());
    }
}

#[test]
fn a_program_that_is_interpreted_seeds_its_maps() {
    seeds_maps_and_sets("seed_interpreted", &["run", "--interpret"]);
}

#[cfg(feature = "llvm")]
#[test]
fn a_built_program_seeds_its_maps() {
    seeds_maps_and_sets("seed_built", &["run"]);
}
