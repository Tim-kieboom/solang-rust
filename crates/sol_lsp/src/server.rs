//! The messages of the protocol, and which projects have to be checked again.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use ast::CrateId;
use compiler::{Compiler, Mode, STANDARD_FOLDER, STANDARD_NAME};
use serde_json::{Value, json};

use crate::compile::{Compiled, compile};
use crate::documents::{Documents, full_path};
use crate::std_cache::StdCache;
use crate::{definition, diagnostics, hover, position, project, uri};

const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_REQUEST: i32 = -32600;

/// The state of one session with an editor.
pub struct Server {
    documents: Documents,
    /// the folders of the projects that changed since they were checked
    changed: BTreeSet<PathBuf>,
    /// per project, the files that show diagnostics in the editor, by the URI they were published under
    shown: BTreeMap<PathBuf, BTreeSet<String>>,
    /// the last check of each project, which hovers are answered from while nothing changed
    checked: BTreeMap<PathBuf, Compiled>,
    std_cache: StdCache,
    /// the project that was last worked on, whose `std` answers for a file of the cache
    last: Option<PathBuf>,
    shut_down: bool,
    exit_status: Option<u8>,
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

impl Server {
    pub fn new() -> Self {
        Self {
            documents: Documents::default(),
            changed: BTreeSet::new(),
            shown: BTreeMap::new(),
            checked: BTreeMap::new(),
            std_cache: StdCache::of_user(),
            last: None,
            shut_down: false,
            exit_status: None,
        }
    }

    /// Writes the files of `std` that an editor is sent to below `folder`, not in the cache of the user.
    pub fn with_std_cache(mut self, folder: PathBuf) -> Self {
        self.std_cache = StdCache::in_folder(&folder);
        self
    }

    /// Takes one message of the editor and gives what is answered at once.
    pub fn handle(&mut self, message: &Value) -> Vec<Value> {
        let Some(method) = message["method"].as_str() else {
            return vec![];
        };
        match message.get("id") {
            Some(id) => vec![self.request(id, method, &message["params"])],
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

    fn request(&mut self, id: &Value, method: &str, params: &Value) -> Value {
        if self.shut_down {
            return error(id, INVALID_REQUEST, "the server was shut down");
        }
        match method {
            "initialize" => answer(
                id,
                json!({
                    // 1: the whole document with every change
                    "capabilities": {
                        "textDocumentSync": {"openClose": true, "change": 1, "save": true},
                        "hoverProvider": true,
                        "definitionProvider": true,
                    },
                    "serverInfo": {"name": "sol-lsp", "version": env!("CARGO_PKG_VERSION")},
                }),
            ),
            "textDocument/hover" => answer(id, self.hover(params)),
            "textDocument/definition" => answer(id, self.definition(params)),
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
        // code that is half typed may reach a bug of the compiler, which must not end the session
        let checked = catch_unwind(AssertUnwindSafe(|| {
            let compiled = self.compile_project(folder);
            let found = diagnostics::of(folder, &compiled);
            (compiled, found)
        }));
        let Ok((compiled, found)) = checked else {
            self.checked.remove(folder);
            return vec![notification(
                "window/showMessage",
                json!({"type": 1, "message": "sol-lsp: the compiler crashed, see the log of the server"}),
            )];
        };
        self.checked.insert(folder.to_path_buf(), compiled);
        self.last = Some(folder.to_path_buf());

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

    fn compile_project(&self, folder: &Path) -> Compiled {
        let tests = self
            .documents
            .inside(folder)
            .any(|path| project::mode_for(folder, path) == Mode::Test);
        let mode = if tests { Mode::Test } else { Mode::Normal };
        compile(folder, mode, &self.documents)
    }

    fn hover(&mut self, params: &Value) -> Value {
        self.answer_at(params, |_, compiler, krate, path, line, character| {
            hover::hover(compiler, krate, path, line, character)
        })
    }

    fn definition(&mut self, params: &Value) -> Value {
        self.answer_at(params, |server, compiler, krate, path, line, character| {
            let found = definition::definition(compiler, krate, path, line, character);
            let place = found.and_then(|(path, text, span)| {
                // `std` is compiled from files that are not on disk
                let uri = if path.starts_with(STANDARD_FOLDER) {
                    server.uri_of(&server.std_cache.file_of(path)?)
                } else {
                    server.uri_of(path)
                };
                Some(json!({"uri": uri, "range": position::range_of(text, span)}))
            });
            place.unwrap_or(Value::Null)
        })
    }

    /// Asks `ask` about the place that `params` name, of a check of the text as it is now.
    fn answer_at(
        &mut self,
        params: &Value,
        ask: impl FnOnce(&Self, &Compiler, CrateId, &Path, usize, usize) -> Value,
    ) -> Value {
        let path = params["textDocument"]["uri"]
            .as_str()
            .and_then(uri::to_path)
            .map(|path| full_path(&path));
        let line = params["position"]["line"].as_u64();
        let character = params["position"]["character"].as_u64();
        let (Some(path), Some(line), Some(character)) = (path, line, character) else {
            return Value::Null;
        };
        // a file of `std` has no project: the one that led to it holds its typed code
        let standard = self.std_cache.name_of(&path);
        let folder = match standard {
            Some(_) => self.last.clone(),
            None => project::folder_of(&path),
        };
        let Some(folder) = folder else {
            return Value::Null;
        };
        self.last = Some(folder.clone());
        catch_unwind(AssertUnwindSafe(|| {
            // the text may have changed since the last check, which is still to come
            if self.changed.contains(&folder) || !self.checked.contains_key(&folder) {
                let compiled = self.compile_project(&folder);
                self.checked.insert(folder.clone(), compiled);
            }
            let compiled = &self.checked[&folder];
            let krate = match standard {
                Some(_) => compiled
                    .compiler
                    .crates()
                    .by_name(STANDARD_NAME)
                    .map(|map| map.krate()),
                None => compiled.krate,
            };
            match krate {
                Some(krate) => ask(
                    self,
                    &compiled.compiler,
                    krate,
                    standard.as_deref().unwrap_or(&path),
                    line as usize,
                    character as usize,
                ),
                None => Value::Null,
            }
        }))
        .unwrap_or(Value::Null)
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
