//! `sol test`.

mod common;

use common::{program, sol, write};

#[test]
fn every_test_runs_and_is_reported() {
    let folder = program("test_run", "pub main() {}\n");
    write(
        &folder,
        "src/test_main.sol",
        "#[test]\nadds() => assertEq(1 + 1, 2)\n\n#[test]\nfails() {\n    println(\"seen\")\n    assertEq(1, 2)\n}\n\n#[test]\n#[shouldPanic]\npanics() => panic(\"no\")\n",
    );
    write(
        &folder,
        "tests/test_outside.sol",
        "#[test]\noutside() => assert(true)\n",
    );

    let ran = sol(&folder, &["test"]);

    assert_eq!(ran.status, Some(1), "{}", ran.errors);
    for line in [
        "test adds ... ok",
        "test fails ... FAILED",
        "test panics ... ok",
        "test outside ... ok",
        "3 passed, 1 failed",
    ] {
        assert!(ran.output.contains(line), "{line}\n{}", ran.output);
    }
    // what a failed test wrote is shown
    assert!(ran.output.contains("seen"), "{}", ran.output);
    assert!(ran.output.contains("left: 1"), "{}", ran.output);
}

#[test]
fn a_project_whose_tests_pass_ends_with_status_0() {
    let folder = program("test_pass", "pub main() {}\n");
    write(
        &folder,
        "src/test_main.sol",
        "#[test]\nholds() => assert(true)\n",
    );

    let ran = sol(&folder, &["test"]);

    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    assert!(ran.output.contains("1 passed, 0 failed"), "{}", ran.output);
}

/// A failed test says where it panicked and shows the line, and the failed ones are listed at the end.
#[test]
fn a_failed_test_says_where_it_panicked() {
    let folder = program("test_where", "pub main() {}\n");
    write(
        &folder,
        "src/test_main.sol",
        "helper(n int) {\n    assertEq(n, 2)\n}\n\n#[test]\nwrong() {\n    helper(1)\n}\n\n#[test]\nfalse_() => assert(false)\n\n#[test]\noverflows() {\n    mut x := 255u8\n    x += 1\n}\n",
    );

    let ran = sol(&folder, &["test"]);

    assert_eq!(ran.status, Some(1), "{}", ran.errors);
    for part in [
        // shown as a fault is: where the failed check is written, not where the test or `std` is
        "Error[Panic] at ",
        "src/test_main.sol:2:5 - 19:\nassertion failed\n",
        " 2.│     assertEq(n, 2)\n",
        "src/test_main.sol:11:13 - 26:\nassertion failed\n",
        "src/test_main.sol:16:5 - 11:\narithmetic overflow\n",
        "└──",
        "---- wrong ----",
        "failures:\n    wrong\n    false_\n    overflows\n",
        "0 passed, 3 failed",
    ] {
        assert!(ran.output.contains(part), "{part}\n{}", ran.output);
    }
}

/// A test that takes an `Fs` gets an empty file system in memory of its own (GRAMMAR 11.5).
#[test]
fn a_test_takes_a_file_system_in_memory() {
    let folder = program("test_fs", "pub main() {}\n");
    write(
        &folder,
        "src/test_main.sol",
        "import (\n    std.fs.Fs\n)\n\n#[test]\nwritesAndReads(fs Fs) {\n    other := fs.copy\n    other.write(\"a.txt\".copy, \"one\".copy).Err{panic}\n    other.write(\"a.txt\".copy, \"two\".copy).Err{panic}\n    assertEq(fs.readToStr(\"a.txt\").Err{panic}, \"two\")\n}\n\n#[test]\nstartsEmpty(fs Fs) {\n    assert(fs.readToStr(\"a.txt\") is .Err(..))\n}\n\n#[test]\nsaysWhatIsMissing(fs Fs) {\n    _ := fs.readToStr(\"nowhere\").Err{panic}\n}\n",
    );

    let ran = sol(&folder, &["test"]);

    for part in [
        "test writesAndReads ... ok",
        "test startsEmpty ... ok",
        "test saysWhatIsMissing ... FAILED",
        "no such file",
        "2 passed, 1 failed",
    ] {
        assert!(
            ran.output.contains(part),
            "{part}\n{}{}",
            ran.output,
            ran.errors
        );
    }
}

#[test]
fn a_test_has_an_environment_without_variables() {
    let folder = program("test_env", "pub main() {}\n");
    write(
        &folder,
        "src/test_main.sol",
        "import (\n    std.env.Env\n)\n\n#[test]\nhasNoPath(env Env) {\n    assert(env.var(\"PATH\") is None)\n}\n\n#[test]\nhasNoPathInTheSystem(sys System) {\n    assert(sys.env.var(\"PATH\") is None)\n}\n",
    );

    let ran = sol(&folder, &["test"]);

    assert!(
        ran.output.contains("2 passed, 0 failed"),
        "{}{}",
        ran.output,
        ran.errors
    );
}

#[test]
fn a_test_that_passes_its_system_on_starts_no_program() {
    let folder = program("test_process", "pub main() {}\n");
    write(
        &folder,
        "src/test_main.sol",
        "import (\n    std.process.Command\n)\n\nstart(sys &System) {\n    command := Command(program: \"true\".copy, args: [dyn]str.())\n    _ := sys.process.run(&command)\n}\n\n#[test]\nstartsOne(sys System) {\n    start(&sys)\n}\n",
    );

    let ran = sol(&folder, &["test"]);

    for part in ["a test cannot start a program", "0 passed, 1 failed"] {
        assert!(
            ran.output.contains(part),
            "{part}\n{}{}",
            ran.output,
            ran.errors
        );
    }
}

#[test]
fn a_test_gets_the_real_backends_it_asks_for() {
    let folder = program("test_real", "pub main() {}\n");
    write(
        &folder,
        "src/test_main.sol",
        "import (\n    std.env.Env\n    std.fs.Fs\n    std.process.{Command, Process}\n)\n\n#[test]\n#[real(process)]\nstartsOne(process Process) {\n    command := Command(program: \"echo\".copy, args: [dyn]str.())\n    assertEq(process.run(&command).Err{panic}.status, 0)\n}\n\n#[test]\n#[real(env)]\n#[real(process)]\nhasAPath(sys System) {\n    assert(sys.env.var(\"PATH\") is Some(..))\n    assert(sys.fs.readToStr(\"real.txt\") is .Err(..))\n    command := Command(program: \"true\".copy, args: [dyn]str.())\n    _ := sys.process.run(&command).Err{panic}\n}\n\n#[test]\n#[real(fs)]\nwritesAFile(fs Fs, env Env) {\n    fs.write(\"real.txt\".copy, \"kept\".copy).Err{panic}\n    assert(env.var(\"PATH\") is None)\n}\n",
    );

    let ran = sol(&folder, &["test"]);

    assert!(
        ran.output.contains("3 passed, 0 failed"),
        "{}{}",
        ran.output,
        ran.errors
    );
    let written = std::fs::read_to_string(folder.join("real.txt")).expect("a file");
    assert_eq!(written, "kept");
}
