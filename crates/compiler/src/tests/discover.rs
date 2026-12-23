use crate::{DiskFileSystem, Mode, discover::discover, tests::TemporaryCrate};

fn paths(krate: &TemporaryCrate, mode: Mode) -> Vec<String> {
    let discovery = discover(&DiskFileSystem, krate.path(), mode);
    krate.relative(discovery.files.iter().map(|file| &file.path))
}

fn packages(krate: &TemporaryCrate, mode: Mode) -> Vec<String> {
    let discovery = discover(&DiskFileSystem, krate.path(), mode);
    let mut packages: Vec<String> = vec![];
    for file in &discovery.files {
        let package = file.package.to_string_lossy().replace('\\', "/");
        if packages.last() != Some(&package) {
            packages.push(package);
        }
    }
    packages
}

#[test]
fn the_files_of_a_folder_are_sorted_by_name() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/b.sol", "")
        .file("src/a.sol", "")
        .file("src/c.sol", "");

    assert_eq!(
        paths(&krate, Mode::Normal),
        ["src/main.sol", "src/a.sol", "src/b.sol", "src/c.sol"]
    );
}

#[test]
fn main_and_lib_come_first_in_the_root_package() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/a.sol", "")
        .file("src/lib.sol", "")
        .file("src/main.sol", "")
        .file("src/z.sol", "");

    assert_eq!(
        paths(&krate, Mode::Normal),
        ["src/main.sol", "src/lib.sol", "src/a.sol", "src/z.sol"]
    );
}

#[test]
fn a_main_or_lib_in_a_subfolder_is_an_ordinary_file() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/lib.sol", "")
        .file("src/net/z.sol", "")
        .file("src/net/main.sol", "")
        .file("src/net/a.sol", "");

    assert_eq!(
        paths(&krate, Mode::Normal),
        [
            "src/lib.sol",
            "src/net/a.sol",
            "src/net/main.sol",
            "src/net/z.sol"
        ]
    );
}

#[test]
fn the_files_of_a_folder_come_before_its_subfolders() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/zeta.sol", "")
        .file("src/b/inner.sol", "")
        .file("src/a/inner.sol", "")
        .file("src/a/deep/inner.sol", "")
        .file("src/a/second.sol", "");

    assert_eq!(
        paths(&krate, Mode::Normal),
        [
            "src/main.sol",
            "src/zeta.sol",
            "src/a/inner.sol",
            "src/a/second.sol",
            "src/a/deep/inner.sol",
            "src/b/inner.sol",
        ]
    );
}

#[test]
fn a_file_knows_its_package_folder() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/net/http/client.sol", "")
        .file("src/net/tcp.sol", "");

    assert_eq!(
        packages(&krate, Mode::Normal),
        ["src", "src/net", "src/net/http"]
    );
}

#[test]
fn only_sol_files_are_read() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/notes.txt", "")
        .file("src/readme", "")
        .file("src/solid.so", "")
        .file("src/upper.SOL", "")
        .file("src/other.sol.bak", "");

    assert_eq!(paths(&krate, Mode::Normal), ["src/main.sol"]);
}

#[test]
fn normal_mode_skips_test_and_bench_files_at_every_depth() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/test_lexer.sol", "")
        .file("src/bench_sort.sol", "")
        .file("src/net/client.sol", "")
        .file("src/net/test_client.sol", "")
        .file("src/testing.sol", "")
        .file("src/contest_a.sol", "");

    assert_eq!(
        paths(&krate, Mode::Normal),
        [
            "src/main.sol",
            "src/contest_a.sol",
            "src/testing.sol",
            "src/net/client.sol",
        ]
    );
}

#[test]
fn test_mode_reads_test_and_bench_files_too() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/test_lexer.sol", "")
        .file("src/bench_sort.sol", "")
        .file("src/net/test_client.sol", "");

    assert_eq!(
        paths(&krate, Mode::Test),
        [
            "src/main.sol",
            "src/bench_sort.sol",
            "src/test_lexer.sol",
            "src/net/test_client.sol",
        ]
    );
}

#[test]
fn the_tests_folder_next_to_src_is_only_read_in_test_mode() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("tests/api.sol", "")
        .file("tests/deep/more.sol", "");

    assert_eq!(paths(&krate, Mode::Normal), ["src/main.sol"]);
    assert_eq!(
        paths(&krate, Mode::Test),
        ["src/main.sol", "tests/api.sol", "tests/deep/more.sol"]
    );
}

#[test]
fn the_tests_folder_is_a_package_of_its_own_and_has_no_root_files() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("tests/main.sol", "")
        .file("tests/a.sol", "");

    assert_eq!(
        paths(&krate, Mode::Test),
        ["src/main.sol", "tests/a.sol", "tests/main.sol"]
    );
    assert_eq!(packages(&krate, Mode::Test), ["src", "tests"]);
}

#[test]
fn a_tests_folder_inside_src_is_an_ordinary_package() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/tests/inner.sol", "");

    assert_eq!(
        paths(&krate, Mode::Normal),
        ["src/main.sol", "src/tests/inner.sol"]
    );
}

#[test]
fn folders_that_start_with_a_dot_are_skipped() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/.hidden/a.sol", "")
        .file("src/net/.cache/b.sol", "")
        .file("src/net/c.sol", "");

    assert_eq!(
        paths(&krate, Mode::Normal),
        ["src/main.sol", "src/net/c.sol"]
    );
}

#[test]
fn a_folder_without_sol_files_is_no_package_but_its_subfolders_are_walked() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/empty/notes.txt", "")
        .file("src/outer/deep/inner.sol", "")
        .folder("src/nothing");

    assert_eq!(packages(&krate, Mode::Normal), ["src", "src/outer/deep"]);
}

#[test]
fn a_folder_with_only_test_files_is_no_package_in_normal_mode() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/net/test_client.sol", "");

    assert_eq!(packages(&krate, Mode::Normal), ["src"]);
    assert_eq!(packages(&krate, Mode::Test), ["src", "src/net"]);
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed() {
    use std::os::unix::fs::symlink;

    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/real/a.sol", "")
        .file("outside/secret.sol", "");

    // a loop to the parent, a link to a folder outside, and a link to a file
    symlink(krate.path().join("src"), krate.path().join("src/real/loop")).expect("symlink");
    symlink(
        krate.path().join("outside"),
        krate.path().join("src/linked"),
    )
    .expect("symlink");
    symlink(
        krate.path().join("outside/secret.sol"),
        krate.path().join("src/alias.sol"),
    )
    .expect("symlink");

    assert_eq!(
        paths(&krate, Mode::Normal),
        ["src/main.sol", "src/real/a.sol"]
    );
}

#[test]
fn a_root_file_is_main_or_lib_in_the_root_package() {
    let has_root = |files: &[&str]| {
        let krate = TemporaryCrate::new();
        for file in files {
            krate.file(file, "");
        }
        krate.folder("src");
        discover(&DiskFileSystem, krate.path(), Mode::Normal).has_root_file
    };

    assert!(has_root(&["src/main.sol"]));
    assert!(has_root(&["src/lib.sol"]));
    assert!(has_root(&["src/main.sol", "src/lib.sol"]));
    assert!(!has_root(&["src/a.sol"]));
    assert!(!has_root(&["src/net/main.sol"]));
    assert!(!has_root(&["src/net/lib.sol"]));
    assert!(!has_root(&[]));
}

#[test]
fn a_root_file_in_tests_is_no_root_file() {
    let krate = TemporaryCrate::new();
    krate.file("tests/main.sol", "").folder("src");

    assert!(!discover(&DiskFileSystem, krate.path(), Mode::Test).has_root_file);
}

#[test]
fn a_missing_src_folder_is_reported_not_a_panic() {
    let krate = TemporaryCrate::new();
    let discovery = discover(&DiskFileSystem, krate.path(), Mode::Normal);

    assert!(discovery.files.is_empty());
    assert_eq!(discovery.unreadable.len(), 1);
    assert!(!discovery.has_root_file);
}

#[test]
fn a_missing_tests_folder_is_not_an_error_in_test_mode() {
    let krate = TemporaryCrate::new();
    krate.file("src/main.sol", "");

    let discovery = discover(&DiskFileSystem, krate.path(), Mode::Test);
    assert!(discovery.unreadable.is_empty());
    assert_eq!(discovery.files.len(), 1);
}

#[test]
fn gol_files_are_found_and_carry_their_language() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/b.gol", "")
        .file("src/main.gol", "")
        .file("src/a.gol", "");

    let discovery = discover(&DiskFileSystem, krate.path(), Mode::Normal);
    assert_eq!(
        krate.relative(discovery.files.iter().map(|file| &file.path)),
        ["src/main.gol", "src/a.gol", "src/b.gol"]
    );
    assert!(
        discovery
            .files
            .iter()
            .all(|file| file.language == ast::Language::Gol)
    );
    assert!(discovery.has_root_file);
}

#[test]
fn main_and_lib_of_either_language_come_first_and_are_roots() {
    let krate = TemporaryCrate::new();
    krate.file("src/a.gol", "").file("src/lib.gol", "");

    let discovery = discover(&DiskFileSystem, krate.path(), Mode::Normal);
    assert!(discovery.has_root_file);
    assert_eq!(
        krate.relative(discovery.files.iter().map(|file| &file.path)),
        ["src/lib.gol", "src/a.gol"]
    );
}

#[test]
fn a_package_with_both_languages_is_reported_once() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/net/a.sol", "")
        .file("src/net/b.gol", "")
        .file("src/net/c.gol", "");

    let discovery = discover(&DiskFileSystem, krate.path(), Mode::Normal);
    let mixed: Vec<String> = discovery
        .mixed
        .iter()
        .map(|package| package.to_string_lossy().replace('\\', "/"))
        .collect();
    assert_eq!(mixed, ["src/net"]);
}

#[test]
fn packages_of_different_languages_are_not_mixed() {
    let krate = TemporaryCrate::new();
    krate.file("src/main.sol", "").file("src/fast/a.gol", "");

    assert!(
        discover(&DiskFileSystem, krate.path(), Mode::Normal)
            .mixed
            .is_empty()
    );
}
