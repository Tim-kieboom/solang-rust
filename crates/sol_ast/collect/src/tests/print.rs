use super::collect_all;

fn printed(sources: &[(&str, &str)]) -> String {
    collect_all(sources).printed()
}

fn section<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    text.split("\n\n")
        .find(|block| block.starts_with(name))
        .map(|block| block.lines().skip(1).map(str::trim).collect())
        .unwrap_or_default()
}

#[test]
fn the_header_names_the_crate_and_counts_the_definitions() {
    let text = printed(&[("src/main.sol", "main() {}\nstruct Point(x int)")]);
    assert_eq!(text.lines().next(), Some("crate app (3 definitions)"));
}

#[test]
fn packages_are_listed_with_their_folder_and_name() {
    let text = printed(&[
        ("src/main.sol", "main() {}"),
        ("src/net/client.sol", "pub struct Client(id int)"),
        ("src/net/tcp/socket.sol", "pub struct Socket(id int)"),
    ]);

    assert_eq!(
        section(&text, "packages"),
        ["#0 src (root)", "#1 src/net net", "#2 src/net/tcp net.tcp"]
    );
}

#[test]
fn a_definition_line_has_the_id_the_kind_the_visibility_the_path_and_the_place() {
    let text = printed(&[("src/main.sol", "pub(crate) struct Point(x int)")]);

    let lines = section(&text, "definitions");
    assert_eq!(
        lines[0],
        "#0    struct          pub(crate)  app.Point  (src/main.sol:1)"
    );
    assert!(
        lines[1].starts_with("#1    field           private     app.Point::x"),
        "{}",
        lines[1]
    );
}

#[test]
fn definitions_are_in_id_order() {
    let text = printed(&[("src/b.sol", "second() {}"), ("src/a.sol", "first() {}")]);

    let lines = section(&text, "definitions");
    assert!(lines[0].contains("app.second"));
    assert!(lines[1].contains("app.first"));
}

#[test]
fn unattached_methods_have_their_own_section() {
    let text = printed(&[("src/main.sol", "u8::maximum() u8 => 255")]);

    assert_eq!(section(&text, "unattached"), ["#0 app.u8::maximum"]);
}

#[test]
fn a_map_without_unattached_methods_imports_or_impls_has_no_such_section() {
    let text = printed(&[("src/main.sol", "main() {}")]);

    for name in ["unattached", "impls", "imports"] {
        assert!(!text.contains(&format!("\n{name}\n")), "{name}");
    }
}

#[test]
fn imports_are_written_as_the_source_has_them() {
    let text = printed(&[(
        "src/main.sol",
        "import crate.net\n\
         import crate.net.{this, Tcp as T, Udp}\n\
         import crate.util.*\n\
         pub import .visualize\n\
         import crate.a as b\n\
         main() {}",
    )]);

    assert_eq!(
        section(&text, "imports"),
        [
            "src/main.sol [src]: import crate.net",
            "src/main.sol [src]: import crate.net.{this, Tcp as T, Udp}",
            "src/main.sol [src]: import crate.util.*",
            "src/main.sol [src]: pub import .visualize",
            "src/main.sol [src]: import crate.a as b",
        ]
    );
}

#[test]
fn the_names_of_each_package_are_listed_per_namespace_sorted() {
    let text = printed(&[(
        "src/main.sol",
        "zeta() {}\nalpha() {}\nstruct Point(x int)\nPoint() {}\nenum Color(Red)",
    )]);

    assert_eq!(
        section(&text, "names"),
        ["src type: Color, Point", "src value: Point, alpha, zeta"]
    );
}

#[test]
fn printing_twice_gives_the_same_text() {
    let sources = [
        ("src/main.sol", "main() {}\nstruct Point(x int)"),
        ("src/b.sol", "Point::length(&this) int => 1"),
    ];
    assert_eq!(printed(&sources), printed(&sources));
}
