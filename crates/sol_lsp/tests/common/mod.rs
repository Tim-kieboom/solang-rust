use std::{fs, path::PathBuf};

use serde_json::json;
use sol_lsp::Server;

/// A project on disk, removed again at the end of the test.
pub struct Project {
    folder: PathBuf,
}

impl Project {
    pub fn new(name: &str, files: &[(&str, &str)]) -> Self {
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

    pub fn uri(&self, path: &str) -> String {
        format!("file://{}", self.folder.join(path).display())
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

pub fn open(server: &mut Server, uri: &str, text: &str) {
    server.handle(&json!({"jsonrpc": "2.0", "method": "textDocument/didOpen",
        "params": {"textDocument": {"uri": uri, "languageId": "sol", "version": 1, "text": text}}}));
}

#[allow(dead_code)] // not every test file changes one
pub fn change(server: &mut Server, uri: &str, text: &str) {
    server.handle(&json!({"jsonrpc": "2.0", "method": "textDocument/didChange",
        "params": {"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": text}]}}));
}

#[allow(dead_code)] // not every test file closes one
pub fn close(server: &mut Server, uri: &str) {
    server.handle(&json!({"jsonrpc": "2.0", "method": "textDocument/didClose",
        "params": {"textDocument": {"uri": uri}}}));
}
