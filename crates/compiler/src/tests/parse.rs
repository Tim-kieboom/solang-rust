use crate::{
    CompileFault, Compiler, DiskFileSystem, DriverFaultKind, DriverFaultTag, Mode, ParsedCrate,
    tests::TemporaryCrate,
};

struct Outcome {
    compiler: Compiler,
    parsed: ParsedCrate,
}

impl Outcome {
    fn faults(&self) -> Vec<CompileFault> {
        self.compiler.faults.clone()
    }

    fn has_driver_fault(&self, check: impl Fn(&DriverFaultKind) -> bool) -> bool {
        self.compiler
            .faults
            .iter()
            .flat_map(|f| match f {
                CompileFault::Driver(v) => Some(v),
                _ => None,
            })
            .any(|fault| check(&fault.kind))
    }

    fn names(&self, krate: &TemporaryCrate) -> Vec<String> {
        krate.relative(self.parsed.files.iter().map(|file| &file.path))
    }
}

fn run(krate: &TemporaryCrate, mode: Mode) -> Outcome {
    let mut compiler = Compiler::new(mode);
    let parsed = compiler.parse_only(krate.path(), &DiskFileSystem);
    Outcome { compiler, parsed }
}

#[test]
fn every_file_of_the_crate_is_parsed_in_walk_order() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "main() {}")
        .file("src/helper.sol", "one() {}\ntwo() {}")
        .file("src/net/client.sol", "connect() {}");

    let outcome = run(&krate, Mode::Normal);
    assert!(outcome.faults().is_empty(), "{:?}", outcome.faults());
    assert_eq!(
        outcome.names(&krate),
        ["src/main.sol", "src/helper.sol", "src/net/client.sol"]
    );

    let items: Vec<usize> = outcome
        .parsed
        .files
        .iter()
        .map(|file| file.file.items.len())
        .collect();
    assert_eq!(items, [1, 2, 1]);
}

#[test]
fn each_file_gets_its_own_id_and_its_path_is_registered() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "")
        .file("src/a.sol", "")
        .file("src/b.sol", "");

    let outcome = run(&krate, Mode::Normal);
    let files = outcome.compiler.ast_context.sources();
    for parsed in &outcome.parsed.files {
        assert_eq!(parsed.file.id, parsed.id);
        let registered = files.get(parsed.id).expect("registered");
        assert_eq!(
            registered.file_name(),
            parsed.path.file_name(),
            "{:?}",
            parsed.id
        );
    }

    let ids: Vec<_> = outcome.parsed.files.iter().map(|file| file.id).collect();
    assert_eq!(ids.len(), 3);
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
}

#[test]
fn the_source_and_package_of_a_file_are_kept() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "main() {}")
        .file("src/net/client.sol", "connect() {}");

    let outcome = run(&krate, Mode::Normal);
    assert_eq!(outcome.parsed.files[0].source, b"main() {}");
    assert_eq!(outcome.parsed.files[0].package, std::path::Path::new("src"));
    assert_eq!(
        outcome.parsed.files[1].package,
        std::path::Path::new("src/net")
    );
}

#[test]
fn a_fault_in_one_file_does_not_stop_the_other_files() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "main() {}")
        .file("src/a_broken.sol", "add(a int, b) int => a")
        .file("src/z_fine.sol", "fine() {}");

    let outcome = run(&krate, Mode::Normal);
    assert!(!outcome.faults().is_empty());
    assert_eq!(
        outcome.names(&krate),
        ["src/main.sol", "src/a_broken.sol", "src/z_fine.sol"]
    );
    assert_eq!(outcome.parsed.files[2].file.items.len(), 1);
}

#[test]
fn the_faults_of_every_file_are_collected() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "main() {")
        .file("src/other.sol", "also(a int, b) int => a");

    let outcome = run(&krate, Mode::Normal);
    let spans: std::collections::HashSet<_> = outcome
        .faults()
        .iter()
        .map(|fault| fault.span().path)
        .collect();
    assert!(spans.len() >= 2, "faults of both files: {spans:?}");
}

#[test]
fn a_crate_without_a_root_file_is_a_fault() {
    let krate = TemporaryCrate::new();
    krate.file("src/helper.sol", "one() {}");

    let outcome = run(&krate, Mode::Normal);
    assert!(outcome.has_driver_fault(|kind| kind.tag() == DriverFaultTag::MissingCrateRoot));
    // the files are still parsed
    assert_eq!(outcome.names(&krate), ["src/helper.sol"]);
}

#[test]
fn a_crate_with_only_a_lib_or_only_a_main_has_a_root() {
    for root in ["src/main.sol", "src/lib.sol"] {
        let krate = TemporaryCrate::new();
        krate.file(root, "");

        let outcome = run(&krate, Mode::Normal);
        assert!(
            !outcome.has_driver_fault(|kind| kind.tag() == DriverFaultTag::MissingCrateRoot),
            "{root}"
        );
    }
}

#[test]
fn a_crate_with_both_main_and_lib_parses_both() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/lib.sol", "pub api() {}")
        .file("src/main.sol", "main() {}");

    let outcome = run(&krate, Mode::Normal);
    assert!(outcome.faults().is_empty());
    assert_eq!(outcome.names(&krate), ["src/main.sol", "src/lib.sol"]);
}

#[test]
fn test_files_do_not_count_as_a_root_file() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/test_main.sol", "")
        .file("tests/main.sol", "");

    let outcome = run(&krate, Mode::Test);
    assert!(outcome.has_driver_fault(|kind| kind.tag() == DriverFaultTag::MissingCrateRoot));
}

#[test]
fn a_missing_src_folder_is_two_faults_and_no_files() {
    let krate = TemporaryCrate::new();
    let outcome = run(&krate, Mode::Normal);

    assert!(outcome.parsed.files.is_empty());
    assert!(outcome.has_driver_fault(|kind| matches!(kind, DriverFaultKind::Io(_))));
    assert!(outcome.has_driver_fault(|kind| kind.tag() == DriverFaultTag::MissingCrateRoot));
}

#[test]
fn normal_mode_does_not_parse_test_files_and_test_mode_does() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "main() {}")
        .file("src/test_a.sol", "#[test]\ncheck() {}")
        .file("tests/api.sol", "#[test]\napi() {}");

    let normal = run(&krate, Mode::Normal);
    assert_eq!(normal.names(&krate), ["src/main.sol"]);

    let test = run(&krate, Mode::Test);
    assert_eq!(
        test.names(&krate),
        ["src/main.sol", "src/test_a.sol", "tests/api.sol"]
    );
    assert!(test.faults().is_empty(), "{:?}", test.faults());
}

#[test]
fn imports_are_not_followed() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "import crate.missing\nmain() {}")
        .file("src/unused/a.sol", "one() {}");

    let outcome = run(&krate, Mode::Normal);
    assert!(outcome.faults().is_empty(), "{:?}", outcome.faults());
    // the package nothing imports is parsed too
    assert_eq!(outcome.names(&krate), ["src/main.sol", "src/unused/a.sol"]);
    assert_eq!(outcome.parsed.files[0].file.imports.len(), 1);
}

#[test]
fn a_file_with_invalid_utf8_is_parsed_and_the_others_too() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "main() {}")
        .bytes("src/broken.sol", &[0xFF, 0xFE, b'\n'])
        .file("src/z.sol", "fine() {}");

    let outcome = run(&krate, Mode::Normal);
    assert!(!outcome.faults().is_empty());
    assert_eq!(
        outcome.names(&krate),
        ["src/main.sol", "src/broken.sol", "src/z.sol"]
    );
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_a_fault_and_the_others_are_parsed() {
    use std::{fs, os::unix::fs::PermissionsExt};

    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "main() {}")
        .file("src/locked.sol", "one() {}")
        .file("src/z.sol", "fine() {}");

    let locked = krate.path().join("src/locked.sol");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("permissions");
    if fs::read(&locked).is_ok() {
        // running as a user that can read anything: nothing to test
        return;
    }

    let outcome = run(&krate, Mode::Normal);
    assert!(outcome.has_driver_fault(|kind| matches!(kind, DriverFaultKind::Io(_))));
    assert_eq!(outcome.names(&krate), ["src/main.sol", "src/z.sol"]);
}

#[test]
fn an_empty_crate_folder_with_an_empty_src_is_only_a_missing_root() {
    let krate = TemporaryCrate::new();
    krate.folder("src");

    let outcome = run(&krate, Mode::Normal);
    assert!(outcome.parsed.files.is_empty());
    assert_eq!(outcome.faults().len(), 1);
    assert!(outcome.has_driver_fault(|kind| kind.tag() == DriverFaultTag::MissingCrateRoot));
}

#[test]
fn a_parsed_crate_is_collected_with_its_packages_and_faults() {
    use collect::Namespace;

    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "main() {}\nstruct Point(x int)")
        .file("src/net/client.sol", "pub struct Client(id int)")
        .file("src/a.sol", "pub(this) helper() {}")
        .file("src/b.sol", "pub(this) helper() {}");

    let Outcome {
        mut compiler,
        parsed,
    } = run(&krate, Mode::Normal);
    assert!(compiler.faults().is_empty());

    let map = compiler
        .collect(&parsed, "app")
        .expect("the crate collects");
    let paths: Vec<String> = map
        .definitions()
        .iter()
        .map(|definition| definition.path().to_string())
        .collect();
    assert_eq!(
        paths,
        [
            "app.main",
            "app.Point",
            "app.Point::x",
            "app.helper",
            "app.helper#1",
            "app.net.Client",
            "app.net.Client::id",
        ]
    );
    assert_eq!(compiler.faults.len(), 1);

    let root = map
        .package_of_folder(std::path::Path::new("src"))
        .expect("root");
    assert_eq!(map.named(root, Namespace::Value, "helper").len(), 2);

    let wrapped = compiler.faults[0].clone();
    assert!(wrapped.message().contains("helper"), "{wrapped}");
}

#[test]
fn a_mixed_package_is_a_fault_and_both_files_are_parsed() {
    let krate = TemporaryCrate::new();
    krate
        .file("src/main.sol", "main() {}")
        .file("src/net/a.sol", "one() {}")
        .file("src/net/b.gol", "two() {}");

    let outcome = run(&krate, Mode::Normal);
    assert!(outcome.has_driver_fault(|kind| matches!(kind, DriverFaultKind::MixedPackage(_))));
    assert_eq!(outcome.names(&krate).len(), 3);
}

#[test]
fn a_gol_file_is_parsed_as_gol_and_a_sol_file_as_sol() {
    let source = "shared struct Site(name str)\n";

    let gol = TemporaryCrate::new();
    gol.file("src/main.gol", "main() {}")
        .file("src/model.gol", source);
    assert!(run(&gol, Mode::Normal).faults().is_empty());

    let sol = TemporaryCrate::new();
    sol.file("src/main.sol", "main() {}")
        .file("src/model.sol", source);
    assert!(!run(&sol, Mode::Normal).faults().is_empty());
}

#[test]
fn the_faults_of_the_parser_reach_the_compiler_as_parse_faults() {
    // review AR4: the parser returns its faults, the compiler is the one place they are kept
    let krate = TemporaryCrate::new();
    krate.file("src/main.sol", "main() { x := ) }");

    let outcome = run(&krate, Mode::Normal);

    assert!(!outcome.faults().is_empty());
    assert!(
        outcome
            .faults()
            .iter()
            .all(|fault| matches!(fault, CompileFault::Parse(_)))
    );
}
