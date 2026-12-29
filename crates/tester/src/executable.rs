//! The executable of the package (slice 5).

use std::path::Path;

use ast::CrateId;
use compiler::{BuildError, Compiler, Optimization};

/// Builds the executable of `root` at `path`, when it has a `main`.
pub(crate) fn build(compiler: &Compiler, root: CrateId, path: &Path) -> Result<(), BuildError> {
    if let Some(built) = compiler.build_executable(root, Optimization::Full, path) {
        built?;
        println!("built {}\n", path.display());
    }
    Ok(())
}
