//! The executable of the package (slice 5): an object file from the LLVM backend, linked with `cc`.

use std::path::Path;
use std::process::Command;

use ast::CrateId;
use compiler::{Compiler, Optimization};

/// Builds the executable of `root` at `path`, when it has a `main`.
pub(crate) fn build(compiler: &Compiler, root: CrateId, path: &Path) -> Result<(), String> {
    let object = path.with_extension("o");
    match compiler.emit_main(root, Optimization::Full, &object) {
        None => return Ok(()),
        Some(Err(error)) => return Err(error.to_string()),
        Some(Ok(())) => {}
    }
    let linked = Command::new("cc")
        .arg(&object)
        .arg("-o")
        .arg(path)
        .arg("-lm")
        .status()
        .map_err(|error| format!("`cc` does not run: {error}"))?;
    if !linked.success() {
        return Err("linking failed".to_string());
    }
    println!("built {}\n", path.display());
    Ok(())
}
