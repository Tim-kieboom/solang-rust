//! The messages of the protocol, and which projects have to be checked again.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use compiler::Mode;
use serde_json::{Value, json};

use crate::documents::{Documents, full_path};
use crate::{diagnostics, project, uri};

const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_REQUEST: i32 = -32600;

/// The state of one session with an editor.
#[derive(Default)]
pub struct Server {
    documents: Documents,
    /// the folders of the projects that changed since they were checked
    changed: BTreeSet<PathBuf>,
    /// per project, the files that show diagnostics in the editor, by the URI they were published under
    shown: BTreeMap<PathBuf, BTreeSet<String>>,
    shut_down: bool,
    exit_status: Option<u8>,
}

impl Server {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes one message of the editor and gives what is answered at once.
    pub fn handle(&mut self, message: &Value) -> Vec<Value> {
        let Some(method) = message["method"].as_str() else {
            return vec![];
        };
        match message.get("id") {
            Some(id) => vec![self.request(id, method)],
            None => {
                self.notification(method, &message["params"]);
                vec![]
            }
        }
    }

    /// Checks the projects that changed since the last call and gives their diagnostics.
    pub fn check(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.changed)
            .iter()
            .flat_map(|folder| self.check_project(folder))
            .collect()
    }

    /// The status to end with, once the editor said `exit`.
    pub fn exit_status(&self) -> Option<u8> {
        self.exit_status
    }

    fn request(&mut self, id: &Value, method: &str) -> Value {
        if self.shut_down {
            return error(id, INVALID_REQUEST, "the server was shut down");
        }
        match method {
            "initialize" => answer(
                id,
                json!({
                    // 1: the whole document with every change
                    "capabilities": {"textDocumentSync": {"openClose": true, "change": 1, "save": true}},
                    "serverInfo": {"name": "sol-lsp", "version": env!("CARGO_PKG_VERSION")},
                }),
            ),
            "shutdown" => {
                self.shut_down = true;
                answer(id, Value::Null)
            }
            _ => error(
                id,
                METHOD_NOT_FOUND,
                &format!("`{method}` is not supported"),
            ),
        }
    }

    fn notification(&mut self, method: &str, params: &Value) {
        if method == "exit" {
            self.exit_status = Some(if self.shut_down { 0 } else { 1 });
            return;
        }
        let document = &params["textDocument"];
        let Some(uri) = document["uri"].as_str() else {
            return;
        };
        let Some(path) = uri::to_path(uri).map(|path| full_path(&path)) else {
            return;
        };
        if !is_source(&path) {
            return;
        }
        match method {
            "textDocument/didOpen" => {
                if let Some(text) = document["text"].as_str() {
                    self.documents
                        .insert(path.clone(), uri.to_owned(), text.to_owned());
                }
            }
            "textDocument/didChange" => {
                let last = params["contentChanges"]
                    .as_array()
                    .and_then(|changes| changes.last());
                if let Some(text) = last.and_then(|change| change["text"].as_str()) {
                    self.documents
                        .insert(path.clone(), uri.to_owned(), text.to_owned());
                }
            }
            "textDocument/didClose" => self.documents.remove(&path),
            // another file may have been written outside the editor
            "textDocument/didSave" => {}
            _ => return,
        }
        if let Some(folder) = project::folder_of(&path) {
            self.changed.insert(folder);
        }
    }

    fn check_project(&mut self, folder: &Path) -> Vec<Value> {
        let tests = self
            .documents
            .inside(folder)
            .any(|path| project::mode_for(folder, path) == Mode::Test);

        let mode = if tests { Mode::Test } else { Mode::Normal };

        // code that is half typed may reach a bug of the compiler, which must not end the session
        let checked = catch_unwind(AssertUnwindSafe(|| {
            diagnostics::check(folder, mode, &self.documents)
        }));
        let Ok(found) = checked else {
            return vec![notification(
                "window/showMessage",
                json!({"type": 1, "message": "sol-lsp: the compiler crashed, see the log of the server"}),
            )];
        };

        let found: BTreeMap<String, Vec<Value>> = found
            .into_iter()
            .map(|(path, list)| (self.uri_of(&path), list))
            .collect();

        let mut published = found.clone();
        let open: Vec<_> = self
            .documents
            .inside(folder)
            .map(|path| self.uri_of(path))
            .collect();

        let before = self.shown.remove(folder).unwrap_or_default();
        for uri in open.into_iter().chain(before) {
            published.entry(uri).or_default();
        }

        self.shown
            .insert(folder.to_path_buf(), found.into_keys().collect());

        published
            .into_iter()
            .map(|(uri, list)| {
                notification(
                    "textDocument/publishDiagnostics",
                    json!({"uri": uri, "diagnostics": list}),
                )
            })
            .collect()
    }

    fn uri_of(&self, path: &Path) -> String {
        match self.documents.get(path) {
            Some(document) => document.uri.clone(),
            None => uri::from_path(path),
        }
    }
}

fn is_source(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "sol" || extension == "gol")
}

fn answer(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn notification(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": method, "params": params})
}
