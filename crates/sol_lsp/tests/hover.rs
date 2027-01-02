mod common;

use common::{Project, change, open};
use serde_json::{Value, json};
use sol_lsp::Server;

const SOURCE: &str = "struct Point(
    x int
    y int
)

double(a int) int => a + a

identity<T>(value T) T => value

pub main() {
    mut count := 1
    count += 1
    name := \"sol\"
    p := Point(x: count, y: 2)
    sum := double(p.x)
    add := Fn{n int => n + sum}
    same := identity(true)
    println(f\"{name}{add(1)}{same}\")
}
";

/// What hovering says at the `nth` place where `at` is written, `None` for nothing.
fn hover_in(name: &str, text: &str, at: &str, nth: usize) -> Option<String> {
    let project = Project::new(name, &[("src/main.sol", text)]);
    let uri = project.uri("src/main.sol");
    let mut server = Server::new();
    open(&mut server, &uri, text);
    server.check();
    hover(&mut server, &uri, text, at, nth)
}

fn hover(server: &mut Server, uri: &str, text: &str, at: &str, nth: usize) -> Option<String> {
    let (byte, _) = text.match_indices(at).nth(nth).unwrap();
    let before = &text[..byte];
    let line = before.matches('\n').count();
    let column = &before[before.rfind('\n').map_or(0, |end| end + 1)..];
    let answer = server.handle(
        &json!({"jsonrpc": "2.0", "id": 5, "method": "textDocument/hover",
        "params": {"textDocument": {"uri": uri},
            "position": {"line": line, "character": column.encode_utf16().count()}}}),
    );
    match &answer[0]["result"] {
        Value::Null => None,
        result => {
            let value = result["contents"]["value"].as_str().unwrap();
            let inner = value.strip_prefix("```sol\n")?.strip_suffix("\n```")?;
            Some(inner.to_owned())
        }
    }
}

fn says(name: &str, at: &str, nth: usize) -> Option<String> {
    hover_in(name, SOURCE, at, nth)
}

#[test]
fn a_local_shows_where_it_is_declared_and_used() {
    assert_eq!(
        says("declared", "count", 0).as_deref(),
        Some("mut count int")
    );
    assert_eq!(says("used", "count", 1).as_deref(), Some("mut count int"));
    assert_eq!(says("string", "name", 0).as_deref(), Some("name &str"));
    assert_eq!(says("struct", "p :=", 0).as_deref(), Some("p Point"));
}

#[test]
fn a_parameter_shows_its_type() {
    assert_eq!(says("parameter", "a int", 0).as_deref(), Some("a int"));
    assert_eq!(says("parameter-use", "a + a", 0).as_deref(), Some("a int"));
}

#[test]
fn a_parameter_of_a_generic_function_shows_a_type() {
    assert_eq!(says("generic", "value T", 0).as_deref(), Some("value T"));
}

#[test]
fn a_field_shows_its_type() {
    assert_eq!(says("field", "x)", 0).as_deref(), Some("x int"));
}

#[test]
fn an_expression_shows_its_type() {
    assert_eq!(says("literal", "\"sol\"", 0).as_deref(), Some("&str"));
}

#[test]
fn a_local_of_a_closure_shows_its_type() {
    assert_eq!(says("closure", "n + sum", 0).as_deref(), Some("n int"));
    assert_eq!(says("capture", "sum}", 0).as_deref(), Some("sum int"));
}

#[test]
fn a_local_in_a_format_string_shows_its_type() {
    assert_eq!(says("format", "name}", 0).as_deref(), Some("name &str"));
}

#[test]
fn a_space_between_statements_says_nothing() {
    assert_eq!(says("space", "    mut count", 0), None);
}

#[test]
fn a_file_with_a_fault_still_answers() {
    let text = "pub main() {\n    x := 1\n    println(f\"{x}{missing}\")\n}\n";
    assert_eq!(
        hover_in("faulty", text, "x :=", 0).as_deref(),
        Some("x int")
    );
    assert_eq!(hover_in("unknown", text, "missing", 0), None);
}

#[test]
fn hover_answers_about_the_text_not_yet_checked() {
    let project = Project::new("stale", &[("src/main.sol", SOURCE)]);
    let uri = project.uri("src/main.sol");
    let mut server = Server::new();
    open(&mut server, &uri, SOURCE);
    server.check();
    let text = "pub main() {\n    flag := true\n    println(f\"{flag}\")\n}\n";
    change(&mut server, &uri, text);
    assert_eq!(
        hover(&mut server, &uri, text, "flag", 0).as_deref(),
        Some("flag bool")
    );
}

#[test]
fn hover_is_offered() {
    let mut server = Server::new();
    let answer =
        server.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}));
    assert_eq!(answer[0]["result"]["capabilities"]["hoverProvider"], true);
}

#[test]
fn a_format_string_never_shows_what_the_compiler_builds_it_with() {
    let text = "const RED := \"r\"\n\npub main() {\n    n := 1\n    println(f\"{RED}a {n + 2}\\\n\")\n    println(f\"{RED}b\")\n}\n";
    let says = |name: &str, at: &str| hover_in(name, text, at, 0);
    assert_eq!(says("constant", "RED}a").as_deref(), Some("const RED &str"));
    assert_eq!(says("sum", "+ 2").as_deref(), Some("int"));
    for (name, at) in [("start", "f\"{RED}b"), ("piece", "b\")")] {
        let found = says(name, at).unwrap_or_default();
        assert!(!found.contains("StringBuilder"), "{at}: {found}");
    }
}

#[test]
fn the_name_of_a_call_shows_the_signature() {
    assert_eq!(
        says("call", "double(p", 0).as_deref(),
        Some("double(a int) int")
    );
    assert_eq!(
        says("generic-call", "identity(true", 0).as_deref(),
        Some("identity<T>(value T) T")
    );
    // the rest of the call still shows what it gives
    assert_eq!(says("call-result", "(p.x)", 0).as_deref(), Some("int"));
}

#[test]
fn the_name_of_a_method_shows_the_signature_with_its_type() {
    let text =
        "pub main(sys System) {\n    fs := sys.fs.copy\n    text := fs.readToStr(\"a\")\n}\n";
    assert_eq!(
        hover_in("method", text, "readToStr", 0).as_deref(),
        Some("Fs::readToStr(&this, path &str) Res<str, IoError>")
    );
}

#[test]
fn an_impl_parameter_is_written_with_its_trait() {
    assert_eq!(
        says("impl", "println(", 0).as_deref(),
        Some("println(value impl Display) none")
    );
}

const CONSTANTS: &str = "const RED := \"r\"
const MAX uint := 10

pub main() {
    const local := 2
    println(f\"{RED}{MAX}{local}\")
}
";

#[test]
fn a_constant_shows_where_it_is_declared_and_used() {
    let says = |name: &str, at: &str, nth| hover_in(name, CONSTANTS, at, nth);
    assert_eq!(says("const", "RED", 0).as_deref(), Some("const RED &str"));
    assert_eq!(
        says("const-use", "RED}", 0).as_deref(),
        Some("const RED &str")
    );
    assert_eq!(
        says("const-typed", "MAX", 0).as_deref(),
        Some("const MAX uint")
    );
    assert_eq!(
        says("const-typed-use", "MAX}", 0).as_deref(),
        Some("const MAX uint")
    );
}

#[test]
fn a_constant_of_a_body_says_that_it_is_one() {
    let says = |name: &str, at: &str| hover_in(name, CONSTANTS, at, 0);
    assert_eq!(
        says("const-local", "local :=").as_deref(),
        Some("const local int")
    );
    assert_eq!(
        says("const-local-use", "local}").as_deref(),
        Some("const local int")
    );
}
