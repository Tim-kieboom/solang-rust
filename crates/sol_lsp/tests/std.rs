mod common;

use std::{fs, path::PathBuf};

use common::{Project, open};
use serde_json::{Value, json};
use sol_lsp::Server;

const MAIN: &str = "pub main(sys System) {
    fs := sys.fs.copy
    text := fs.readToStr(\"a\")
    println(\"b\")
}
";

/// A server that has checked a project, and a cache for `std` that is removed at the end.
struct Session {
    project: Project,
    cache: PathBuf,
    server: Server,
}

impl Session {
    fn new(name: &str) -> Self {
        let project = Project::new(name, &[("src/main.sol", MAIN)]);
        let cache =
            std::env::temp_dir().join(format!("sol-lsp-cache-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&cache);
        let mut server = Server::new().with_std_cache(cache.clone());
        open(&mut server, &project.uri("src/main.sol"), MAIN);
        server.check();
        Self {
            project,
            cache,
            server,
        }
    }

    fn ask(&mut self, method: &str, uri: &str, text: &str, at: &str) -> Value {
        let byte = text.find(at).unwrap();
        let before = &text[..byte];
        let line = before.matches('\n').count();
        let character = before.len() - before.rfind('\n').map_or(0, |end| end + 1);
        self.server
            .handle(&json!({"jsonrpc": "2.0", "id": 4, "method": method,
            "params": {"textDocument": {"uri": uri},
                "position": {"line": line, "character": character}}}))[0]["result"]
            .clone()
    }

    /// Where `at` of `main.sol` is declared: the file, its text and the line that is pointed at.
    fn definition(&mut self, at: &str) -> (String, String, String) {
        let uri = self.project.uri("src/main.sol");
        let result = self.ask("textDocument/definition", &uri, MAIN, at);
        target(&result)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.cache);
    }
}

fn target(result: &Value) -> (String, String, String) {
    let uri = result["uri"].as_str().unwrap().to_owned();
    let text = fs::read_to_string(uri.strip_prefix("file://").unwrap()).unwrap();
    let line = result["range"]["start"]["line"].as_u64().unwrap() as usize;
    let line = text.lines().nth(line).unwrap().to_owned();
    (uri, text, line)
}

#[test]
fn a_function_of_std_leads_into_the_cache() {
    let mut session = Session::new("std-function");
    let (uri, _, line) = session.definition("println");
    assert!(
        uri.starts_with(&format!("file://{}", session.cache.display())),
        "{uri}"
    );
    assert!(uri.ends_with("/src/io/io.sol"), "{uri}");
    assert!(line.starts_with("pub println("), "{line}");
}

#[test]
fn a_method_of_std_leads_to_it() {
    let mut session = Session::new("std-method");
    let (uri, _, line) = session.definition("readToStr");
    assert!(uri.ends_with("/src/fs/fs.sol"), "{uri}");
    assert!(line.contains("readToStr(&this"), "{line}");
}

#[test]
fn a_cached_file_cannot_be_written() {
    let mut session = Session::new("std-readonly");
    let (uri, ..) = session.definition("println");
    let metadata = fs::metadata(uri.strip_prefix("file://").unwrap()).unwrap();
    assert!(metadata.permissions().readonly());
}

#[test]
fn a_file_of_std_answers_hovers_and_definitions() {
    let mut session = Session::new("std-inside");
    let (uri, text, _) = session.definition("readToStr");
    open(&mut session.server, &uri, &text);
    assert_eq!(session.server.check(), Vec::<Value>::new());

    let hover = session.ask("textDocument/hover", &uri, &text, "files := CSize");
    let shown = hover["contents"]["value"].as_str().unwrap_or_default();
    assert!(shown.contains("files "), "{hover}");
    let local = session.ask(
        "textDocument/definition",
        &uri,
        &text,
        "files, name, nameLength) }",
    );
    assert!(target(&local).2.contains("files := CSize"), "{local}");
}

/// `println` has an `impl` parameter, so its body is typed once for each type it is used with.
#[test]
fn a_call_inside_a_generic_function_of_std_leads_on() {
    let mut session = Session::new("std-generic");
    let (uri, text, _) = session.definition("println");
    let result = session.ask(
        "textDocument/definition",
        &uri,
        &text,
        "emit(1, value, \"\\n\")",
    );
    let line = target(&result).2;
    assert!(line.contains("emit"), "{line}");
}

#[test]
fn a_type_of_std_leads_to_it() {
    let mut session = Session::new("std-type");
    let (uri, _, line) = session.definition("System");
    assert!(uri.ends_with(".sol"), "{uri}");
    assert!(line.contains("struct System"), "{line}");
}
