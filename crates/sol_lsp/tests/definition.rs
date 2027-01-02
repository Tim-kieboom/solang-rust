mod common;

use common::{Project, open};
use serde_json::{Value, json};
use sol_lsp::Server;

const OTHER: &str = "pub struct Point(
    x int
    y int
)

pub const LIMIT := 10

pub twice(a int) int => a + a
";

const MAIN: &str = "Point::{
    sum(&this) int => this.x + this.y
}

pub main(sys System) {
    mut count := 1
    count += LIMIT
    p := Point(x: count, y: twice(2))
    q Point := Point(x: p.x, y: p.sum())
    add := Fn{n int => n + count}
    println(f\"{q.y}{add(1)} twice\")
}
";

/// The text of the file and the position that going to the definition of `at` in `main.sol` leads to.
fn target(name: &str, at: &str, nth: usize) -> Option<(&'static str, usize, usize)> {
    let project = Project::new(name, &[("src/main.sol", MAIN), ("src/other.sol", OTHER)]);
    let uri = project.uri("src/main.sol");
    let mut server = Server::new();
    open(&mut server, &uri, MAIN);
    server.check();
    let (line, character) = position(MAIN, at, nth);
    let answer = server.handle(&json!({"jsonrpc": "2.0", "id": 3, "method": "textDocument/definition",
        "params": {"textDocument": {"uri": uri}, "position": {"line": line, "character": character}}}));
    let result = &answer[0]["result"];
    if *result == Value::Null {
        return None;
    }
    let file = if result["uri"] == uri.as_str() {
        MAIN
    } else {
        assert_eq!(result["uri"], project.uri("src/other.sol").as_str());
        OTHER
    };
    let start = &result["range"]["start"];
    let number = |value: &Value| value.as_u64().unwrap() as usize;
    Some((file, number(&start["line"]), number(&start["character"])))
}

/// The line and column of the `nth` place where `at` is written.
fn position(text: &str, at: &str, nth: usize) -> (usize, usize) {
    let (byte, _) = text.match_indices(at).nth(nth).unwrap();
    let before = &text[..byte];
    let line = before.matches('\n').count();
    (
        line,
        before.len() - before.rfind('\n').map_or(0, |end| end + 1),
    )
}

fn in_file(text: &'static str, at: &str, nth: usize) -> Option<(&'static str, usize, usize)> {
    let (line, column) = position(text, at, nth);
    Some((text, line, column))
}

#[test]
fn a_local_leads_to_its_declaration() {
    assert_eq!(target("local", "count +=", 0), in_file(MAIN, "count :=", 0));
    assert_eq!(
        target("parameter", "n + count", 0),
        in_file(MAIN, "n int", 0)
    );
    assert_eq!(target("capture", "count}", 0), in_file(MAIN, "count :=", 0));
    assert_eq!(target("format", "q.y}", 0), in_file(MAIN, "q Point", 0));
}

#[test]
fn a_call_leads_to_the_function() {
    assert_eq!(target("function", "twice(2", 0), in_file(OTHER, "twice", 0));
    assert_eq!(target("method", "sum())", 0), in_file(MAIN, "sum(&this", 0));
}

#[test]
fn a_constant_leads_to_its_declaration() {
    assert_eq!(target("constant", "LIMIT", 0), in_file(OTHER, "LIMIT", 0));
}

#[test]
fn a_field_leads_to_the_field() {
    assert_eq!(target("field", "x, y", 0), in_file(OTHER, "x int", 0));
}

#[test]
fn a_type_leads_to_its_declaration() {
    assert_eq!(
        target("literal", "Point(x: count", 0),
        in_file(OTHER, "Point", 0)
    );
    assert_eq!(
        target("annotation", "Point :=", 0),
        in_file(OTHER, "Point", 0)
    );
    assert_eq!(target("block", "Point::", 0), in_file(OTHER, "Point", 0));
}

#[test]
fn what_has_no_definition_here_leads_nowhere() {
    // `std` has no files an editor can open
    assert_eq!(target("standard", "println", 0), None);
    assert_eq!(target("text", "twice\"", 0), None);
    assert_eq!(target("space", "    mut", 0), None);
}
