use super::collect_all;

fn visualized(sources: &[(&str, &str)]) -> String {
    collect_all(sources).visualized()
}

/// The code of every line, without the comment at its end, and without the comment-only lines.
fn code(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//") && !line.is_empty())
        .map(|line| match line.find("  // #") {
            Some(at) => line[..at].trim_end().to_string(),
            None => line.to_string(),
        })
        .collect()
}

/// The comment-only lines.
fn comments(text: &str) -> Vec<&str> {
    text.lines().filter(|line| line.starts_with("//")).collect()
}

#[test]
fn the_header_names_the_crate_and_counts_the_definitions() {
    let text = visualized(&[("src/main.sol", "main() {}\nstruct Point(x int)")]);
    assert_eq!(text.lines().next(), Some("// crate app (3 definitions)"));
}

#[test]
fn packages_and_files_are_comments() {
    let text = visualized(&[
        ("src/main.sol", "main() {}"),
        ("src/net/client.sol", "pub struct Client(id int)"),
        ("src/net/tcp/socket.sol", "pub struct Socket(id int)"),
    ]);

    let comments = comments(&text);
    assert_eq!(
        &comments[..7],
        [
            "// crate app (5 definitions)",
            "// package src (root)",
            "// file src/main.sol",
            "// package src/net (net)",
            "// file src/net/client.sol",
            "// package src/net/tcp (net.tcp)",
            "// file src/net/tcp/socket.sol",
        ]
    );
}

#[test]
fn a_line_ends_with_the_id_the_path_and_the_line_in_a_comment() {
    let text = visualized(&[("src/main.sol", "\n\nrun() {}")]);

    let line = text
        .lines()
        .find(|line| line.starts_with("run()"))
        .expect("the function is visualized");
    assert!(line.ends_with("// #0 app.run :3"), "{line}");
}

#[test]
fn the_comments_of_neighbouring_lines_line_up() {
    let text = visualized(&[(
        "src/main.sol",
        "struct Point(x int, y int)\nrun() {}\npub(crate) const LIMIT := 1",
    )]);

    let columns: Vec<usize> = text.lines().filter_map(|line| line.find("// #")).collect();
    assert_eq!(columns.len(), 5);
    assert!(
        columns.iter().all(|column| *column == columns[0]),
        "{columns:?}"
    );
}

#[test]
fn functions_and_constants_are_written_with_their_visibility() {
    let text = visualized(&[(
        "src/main.sol",
        "run() {}\npub open() {}\npub(this) shared() {}\npub(crate) internal() {}\nconst LIMIT := 1\npub const MAX := 2",
    )]);

    assert_eq!(
        code(&text),
        [
            "run()",
            "pub open()",
            "pub(this) shared()",
            "pub(crate) internal()",
            "const LIMIT",
            "pub const MAX",
        ]
    );
}

#[test]
fn a_struct_lists_its_fields_with_their_visibility() {
    let text = visualized(&[(
        "src/main.sol",
        "pub struct Data(text str, pub shown int, pub(crate) shared int)\nstruct Empty()",
    )]);

    assert_eq!(
        code(&text),
        [
            "pub struct Data(",
            "    text,",
            "    pub shown,",
            "    pub(crate) shared,",
            ")",
            "struct Empty()",
        ]
    );
}

#[test]
fn enums_and_unions_list_their_variants_without_a_visibility() {
    let text = visualized(&[(
        "src/main.sol",
        "pub enum Color(Red, Green)\nunion Shape(Empty, Circle(int))",
    )]);

    assert_eq!(
        code(&text),
        [
            "pub enum Color(",
            "    Red,",
            "    Green,",
            ")",
            "union Shape(",
            "    Empty,",
            "    Circle,",
            ")",
        ]
    );
}

#[test]
fn a_trait_lists_its_methods_in_braces() {
    let text = visualized(&[(
        "src/main.sol",
        "trait Describe {\n name(&this) str\n describe(&this) str => \"none\"\n}",
    )]);

    assert_eq!(
        code(&text),
        ["trait Describe {", "    name()", "    describe()", "}"]
    );
}

#[test]
fn methods_and_casts_are_written_as_type_colons_name() {
    let text = visualized(&[(
        "src/main.sol",
        "struct Counter(count uint)\npub Counter::reset(&mut this) {}\nCounter::This.(count uint) => This{count}",
    )]);

    assert_eq!(
        code(&text)[3..],
        ["pub Counter::reset()", "Counter::This.()"]
    );
}

#[test]
fn a_method_that_no_type_claimed_is_written_with_its_receiver() {
    let text = visualized(&[("src/main.sol", "u8::maximum() u8 => 255")]);

    assert_eq!(code(&text), ["u8::maximum()"]);
}

#[test]
fn a_method_is_written_in_the_file_it_is_defined_in() {
    let text = visualized(&[
        ("src/types.sol", "pub(this) struct Counter(count uint)"),
        ("src/methods.sol", "Counter::reset(&mut this) {}"),
    ]);

    let comments = comments(&text);
    assert_eq!(comments[2], "// file src/types.sol");
    assert_eq!(comments[3], "// file src/methods.sol");
    let lines: Vec<&str> = text.lines().collect();
    let methods = lines
        .iter()
        .position(|line| *line == "// file src/methods.sol")
        .expect("the file");
    assert!(
        lines[methods + 1].starts_with("Counter::reset()"),
        "{}",
        lines[methods + 1]
    );
}

#[test]
fn imports_are_written_as_statements_at_the_top_of_their_file() {
    let text = visualized(&[(
        "src/main.sol",
        "import crate.net\n\
         import crate.net.{this, Tcp as T, Udp}\n\
         import crate.util.*\n\
         pub import .visualize\n\
         import crate.a as b\n\
         main() {}",
    )]);

    assert_eq!(
        code(&text),
        [
            "import crate.net",
            "import crate.net.{this, Tcp as T, Udp}",
            "import crate.util.*",
            "pub import .visualize",
            "import crate.a as b",
            "main()",
        ]
    );
}

#[test]
fn files_come_in_the_order_they_were_parsed() {
    let text = visualized(&[("src/b.sol", "second() {}"), ("src/a.sol", "first() {}")]);

    assert_eq!(code(&text), ["second()", "first()"]);
    assert!(text.find("// file src/b.sol") < text.find("// file src/a.sol"));
}

#[test]
fn the_names_of_each_package_are_listed_per_namespace_sorted_in_comments() {
    let text = visualized(&[(
        "src/main.sol",
        "zeta() {}\nalpha() {}\nstruct Point(x int)\nPoint() {}\nenum Color(Red)",
    )]);

    let comments = comments(&text);
    assert_eq!(
        &comments[comments.len() - 3..],
        [
            "// names",
            "//   src type: Color, Point",
            "//   src value: Point, alpha, zeta",
        ]
    );
}

#[test]
fn printing_twice_gives_the_same_text() {
    let sources = [
        ("src/main.sol", "main() {}\nstruct Point(x int)"),
        ("src/b.sol", "Point::length(&this) int => 1"),
    ];
    assert_eq!(visualized(&sources), visualized(&sources));
}

#[test]
fn an_import_is_written_as_the_ast_writes_it() {
    let collected = collect_all(&[(
        "src/main.sol",
        "pub import crate.net.{this, Tcp as T}\nimport .util\nimport crate.a as b\nmain() {}",
    )]);
    let text = collected.visualized();

    let mut written = vec![];
    for record in collected.map.imports() {
        let mut writer = utils::visualize::Writer::new();
        ast::visualize::write_import(&mut writer, &record.import);
        written.push(writer.finish());
    }

    assert_eq!(written.len(), 3);
    for line in &written {
        assert!(
            text.lines().any(|text_line| text_line == line),
            "{line:?} is not a line of\n{text}"
        );
    }
}

#[test]
fn a_definition_comment_starts_at_the_shared_comment_column() {
    let text = visualized(&[("src/main.sol", "main() {}")]);

    let line = text
        .lines()
        .find(|line| line.starts_with("main()"))
        .expect("the function is printed");
    assert_eq!(line.find("//"), Some(utils::visualize::COMMENT_COLUMN));
}
