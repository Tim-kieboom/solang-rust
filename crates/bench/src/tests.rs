use compiler::{Compiler, MemoryFileSystem, Mode};

use crate::corpus::{MULTIPLES, SHAPES};

/// The faults of compiling `source` as the `main` of a package.
fn faults(source: &str) -> Vec<String> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/main.sol", source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("shape", "<crate>", &file_system)
        .expect("compiled");
    compiler
        .faults()
        .iter()
        .map(|fault| format!("{fault:?}"))
        .collect()
}

#[test]
fn every_shape_compiles_without_faults() {
    for shape in SHAPES {
        let source = shape.source(shape.n);
        assert_eq!(
            faults(&source),
            Vec::<String>::new(),
            "{}\n{source}",
            shape.name
        );
    }
}

#[test]
fn a_shape_grows_with_its_size() {
    for shape in SHAPES {
        let lengths: Vec<_> = MULTIPLES
            .iter()
            .map(|multiple| shape.source(shape.n * multiple).len())
            .collect();
        assert!(
            lengths.is_sorted() && lengths[0] < lengths[2],
            "{}: {lengths:?}",
            shape.name
        );
    }
}

#[test]
fn the_packages_are_named_by_shape_and_size() {
    assert_eq!(SHAPES[0].package(4), "functions-4n");
}

mod harness {
    use crate::harness::{self, Entry, Measured, Stat};
    use crate::json::Json;
    use crate::table;

    #[test]
    fn the_median_of_an_odd_and_an_even_count() {
        let odd = Stat::of(vec![5, 1, 3]);
        assert_eq!((odd.median, odd.fastest), (3, 1));
        let even = Stat::of(vec![4, 1, 2, 3]);
        assert_eq!((even.median, even.fastest), (2, 1));
        assert_eq!(Stat::of(Vec::new()), Stat::default());
    }

    /// What a child prints for two rounds, with every stage taking `stage` nanoseconds.
    fn printed(stage: u64) -> String {
        let stages = harness::stage_names().len();
        let round = |total: u64| {
            let times = vec![stage.to_string(); stages].join(" ");
            format!("round {total} {times}\n")
        };
        format!("{}{}faults 2\npeak 4096\n", round(30), round(10))
    }

    #[test]
    fn what_a_round_prints_is_read_back() {
        let measured = harness::parse_one("x", &printed(7)).expect("read");
        assert_eq!(
            measured.total,
            Stat {
                median: 20,
                fastest: 10
            }
        );
        assert_eq!(measured.stages.len(), harness::stage_names().len());
        assert!(measured.stages.iter().all(|(_, stat)| stat.median == 7));
        assert_eq!((measured.faults, measured.peak_kib), (2, Some(4096)));
        assert!(harness::parse_one("x", "faults 0\n").is_err());
        assert!(harness::parse_one("x", "round ten\n").is_err());
    }

    #[test]
    fn saved_results_are_read_back_the_same() {
        let measured: Vec<Measured> = ["std", "a \"quoted\"\nname"]
            .iter()
            .map(|name| harness::parse_one(name, &printed(3)).expect("read"))
            .collect();
        let mut text = String::new();
        harness::to_json(&measured, 2).write(&mut text, 0);
        let json = Json::parse(&text).expect("parsed");
        assert_eq!(json.get("rounds").and_then(Json::number), Some(2));
        assert_eq!(harness::from_json(&json).expect("results"), measured);
        assert!(harness::from_json(&Json::parse("{}").expect("parsed")).is_err());
    }

    #[test]
    fn json_that_is_not_whole_is_refused() {
        for text in ["", "{", "[1,", "{\"a\" 1}", "\"open", "1 2", "-1"] {
            assert!(Json::parse(text).is_err(), "{text}");
        }
        assert_eq!(
            Json::parse(" [ ] ").expect("parsed"),
            Json::Array(Vec::new())
        );
    }

    #[test]
    fn a_table_puts_names_left_and_numbers_right() {
        let headers = ["entry", "ms"].map(String::from);
        let rows = [
            vec!["std".into(), "1.5".into()],
            vec!["long".into(), "12.25".into()],
        ];
        let text = table::render("title", 1, &headers, &rows);
        assert_eq!(
            text,
            "\ntitle\n\nentry     ms\n-----  -----\nstd      1.5\nlong   12.25\n"
        );
    }

    #[test]
    fn a_change_is_in_percent_and_noise_is_left_out() {
        assert_eq!(table::change(1_000_000, 1_500_000), "+50%");
        assert_eq!(table::change(2_000_000, 1_000_000), "-50%");
        assert_eq!(table::change(10, 20), "·");
        assert_eq!(table::milliseconds(1_234_567), "1.23");
        assert_eq!(table::milliseconds(123_456_789), "123");
    }

    #[test]
    fn a_round_times_the_stages_of_a_package() {
        let folder = std::env::temp_dir().join(format!("sol-bench-{}", std::process::id()));
        let shapes = crate::corpus::generate(&folder, 1).expect("written");
        let (_, packages) = &shapes[0];
        let entry = Entry {
            name: "functions-1n".into(),
            package: Some(("shape".into(), packages[0].clone())),
        };
        let (stages, total, faults) = harness::round(&entry);
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(faults, 0);
        assert_eq!(stages.len(), harness::stage_names().len());
        assert!(stages.iter().sum::<u64>() <= total, "{stages:?} {total}");
        assert!(stages.iter().any(|&took| took > 0));
    }
}
