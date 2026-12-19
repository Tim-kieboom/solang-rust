//! Runs the collect stage over a parsed crate.

use ast::GlobalContext;
use collect::{CollectFault, DefMap, SourceUnit, collect_crate};

use crate::ParsedCrate;

/// The [`DefMap`] of the crate in `parsed`, which was parsed into the root crate of `context`. `crate_name` starts
/// every `DefPath`. The files are taken in the order of `parse_crate`, so the ids do not depend on the machine.
pub fn collect_parsed(
    parsed: &ParsedCrate,
    context: &GlobalContext,
    crate_name: &str,
) -> (DefMap, Vec<CollectFault>) {
    let units = parsed.files.iter().map(|file| SourceUnit {
        package: &file.package,
        file: &file.file,
    });
    collect_crate(context.root_crate(), crate_name, units)
}
