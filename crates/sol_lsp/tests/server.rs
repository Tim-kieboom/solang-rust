use std::{fs, path::PathBuf};

use serde_json::{Value, json};
use sol_lsp::{Server, transport};

const CLEAN: &str = "pub main() {\n    x := 1\n    println(f\"{x}\")\n}\n";
const UNKNOWN: &str = "pub main() {\n    println(f\"{missing}\")\n}\n";

/// A project on disk, removed again at the end of the test.
struct Project {
    folder: PathBuf,
}

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let folder = std::env::temp_dir().join(format!("sol-lsp-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("src")).unwrap();
        let folder = folder.canonicalize().unwrap();
        let manifest =
            "[info]\nname = \"sample\"\nkind = \"bin\"\nversion = \"0.1.0\"\nedition = \"2026\"\n";
        fs::write(folder.join("Sol.toml"), manifest).unwrap();
        for (path, text) in files {
            fs::write(folder.join(path), text).unwrap();
        }
        Self { folder }
    }

    fn uri(&self, path: &str) -> String {
        format!("file://{}", self.folder.join(path).display())
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn open(server: &mut Server, uri: &str, text: &str) {
    server.handle(&json!({"jsonrpc": "2.0", "method": "textDocument/didOpen",
        "params": {"textDocument": {"uri": uri, "languageId": "sol", "version": 1, "text": text}}}));
}

fn change(server: &mut Server, uri: &str, text: &str) {
    server.handle(&json!({"jsonrpc": "2.0", "method": "textDocument/didChange",
        "params": {"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": text}]}}));
}

fn close(server: &mut Server, uri: &str) {
    server.handle(&json!({"jsonrpc": "2.0", "method": "textDocument/didClose",
        "params": {"textDocument": {"uri": uri}}}));
}

/// The diagnostics published for `uri`, `None` when none were published for it.
fn diagnostics(published: &[Value], uri: &str) -> Option<Vec<Value>> {
    published
        .iter()
        .find(|message| message["params"]["uri"] == uri)
        .map(|message| message["params"]["diagnostics"].as_array().unwrap().clone())
}

fn codes(diagnostics: &[Value]) -> Vec<&str> {
    diagnostics
        .iter()
        .map(|it| it["code"].as_str().unwrap())
        .collect()
}

#[test]
fn a_clean_file_has_no_diagnostics() {
    let project = Project::new("clean", &[("src/main.sol", CLEAN)]);
    let uri = project.uri("src/main.sol");
    let mut server = Server::new();
    open(&mut server, &uri, CLEAN);
    assert_eq!(diagnostics(&server.check(), &uri), Some(vec![]));
}

#[test]
fn the_buffer_is_checked_and_not_the_file() {
    let project = Project::new("buffer", &[("src/main.sol", CLEAN)]);
    let uri = project.uri("src/main.sol");
    let mut server = Server::new();
    open(&mut server, &uri, UNKNOWN);
    let found = diagnostics(&server.check(), &uri).unwrap();
    assert_eq!(codes(&found), ["UnknownName"]);
    assert_eq!(found[0]["severity"], 1);
    assert_eq!(found[0]["source"], "sol");
    assert_eq!(found[0]["range"]["start"]["line"], 1);
}

#[test]
fn a_repaired_file_is_cleared() {
    let project = Project::new("repaired", &[("src/main.sol", CLEAN)]);
    let uri = project.uri("src/main.sol");
    let mut server = Server::new();
    open(&mut server, &uri, UNKNOWN);
    server.check();
    change(&mut server, &uri, CLEAN);
    assert_eq!(diagnostics(&server.check(), &uri), Some(vec![]));
}

#[test]
fn nothing_is_checked_twice() {
    let project = Project::new("twice", &[("src/main.sol", CLEAN)]);
    let mut server = Server::new();
    open(&mut server, &project.uri("src/main.sol"), CLEAN);
    server.check();
    assert_eq!(server.check(), Vec::<Value>::new());
}

#[test]
fn a_closed_file_is_checked_as_it_is_on_disk() {
    let project = Project::new("closed", &[("src/main.sol", CLEAN)]);
    let uri = project.uri("src/main.sol");
    let mut server = Server::new();
    open(&mut server, &uri, UNKNOWN);
    server.check();
    close(&mut server, &uri);
    assert_eq!(diagnostics(&server.check(), &uri), Some(vec![]));
}

#[test]
fn a_new_file_that_was_not_saved_is_checked() {
    let project = Project::new("unsaved", &[("src/main.sol", CLEAN)]);
    let uri = project.uri("src/other.sol");
    let mut server = Server::new();
    open(
        &mut server,
        &uri,
        "other() {\n    println(f\"{missing}\")\n}\n",
    );
    let found = diagnostics(&server.check(), &uri).unwrap();
    assert_eq!(codes(&found), ["UnknownName"]);
}

#[test]
fn columns_count_utf_16_units() {
    // the emoji is one character and two units
    let text = "pub main() {\n    println(f\"😀{missing}\")\n}\n";
    let project = Project::new("utf16", &[("src/main.sol", text)]);
    let uri = project.uri("src/main.sol");
    let mut server = Server::new();
    open(&mut server, &uri, text);
    let found = diagnostics(&server.check(), &uri).unwrap();
    let units = "    println(f\"😀{".encode_utf16().count();
    assert_eq!(found[0]["range"]["start"]["character"], units);
}

#[test]
fn a_uri_with_escapes_names_the_file() {
    let project = Project::new("with space", &[("src/main.sol", CLEAN)]);
    let uri = project.uri("src/main.sol").replace(' ', "%20");
    let mut server = Server::new();
    open(&mut server, &uri, UNKNOWN);
    let found = diagnostics(&server.check(), &uri).unwrap();
    assert_eq!(codes(&found), ["UnknownName"]);
}

#[test]
fn a_file_outside_a_project_is_left_alone() {
    let mut server = Server::new();
    open(&mut server, "file:///nowhere/at/all.sol", UNKNOWN);
    assert_eq!(server.check(), Vec::<Value>::new());
}

#[test]
fn initialize_asks_for_whole_documents() {
    let mut server = Server::new();
    let answer =
        server.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}));
    assert_eq!(answer[0]["id"], 1);
    assert_eq!(
        answer[0]["result"]["capabilities"]["textDocumentSync"]["change"],
        1
    );
}

#[test]
fn an_unknown_request_is_answered_with_an_error() {
    let mut server = Server::new();
    let answer = server.handle(&json!({"jsonrpc": "2.0", "id": 7, "method": "textDocument/hover"}));
    assert_eq!(answer[0]["error"]["code"], -32601);
}

#[test]
fn exit_after_shutdown_ends_well() {
    let mut server = Server::new();
    server.handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "shutdown"}));
    assert_eq!(server.exit_status(), None);
    server.handle(&json!({"jsonrpc": "2.0", "method": "exit"}));
    assert_eq!(server.exit_status(), Some(0));
}

#[test]
fn exit_without_shutdown_is_a_failure() {
    let mut server = Server::new();
    server.handle(&json!({"jsonrpc": "2.0", "method": "exit"}));
    assert_eq!(server.exit_status(), Some(1));
}

#[test]
fn a_message_is_read_back_as_it_was_written() {
    let message = json!({"jsonrpc": "2.0", "method": "é"});
    let mut bytes = vec![];
    transport::write(&mut bytes, &message).unwrap();
    assert!(bytes.starts_with(b"Content-Length: "));
    let mut input = bytes.as_slice();
    assert_eq!(transport::read(&mut input).unwrap(), Some(message));
    assert_eq!(transport::read(&mut input).unwrap(), None);
}
