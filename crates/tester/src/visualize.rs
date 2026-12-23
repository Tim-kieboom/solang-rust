use std::path::Path;

use ast::AstContext;
use collect::DefMap;
use utils::{
    collections::shared_str::SharedStrFactory,
    fault::Faultable,
    span::{FileId, SourceMap},
};

use crate::error::{MolFault, MolFaultKind, MolResult};

const AST_OUTPUT: &str = "visualize/ast.solc";
const TOKENS_OUTPUT: &str = "visualize/tokens.solc";
const COLLECT_OUTPUT: &str = "visualize/collect.solc";
const RESOLVE_OUTPUT: &str = "visualize/resolve.solc";

/// The path of a file for the printouts.
fn path_text(sources: &SourceMap, id: FileId) -> String {
    sources
        .get(id)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn collect(out: &Path, def_map: &DefMap, sources: &SourceMap) -> MolResult {
    let code = collect::visualize::map_to_code(def_map, |id| path_text(sources, id));
    write_output(out, COLLECT_OUTPUT, &code)?;
    println!("collect as code written to {COLLECT_OUTPUT}");
    Ok(())
}

pub fn resolve(
    out: &Path,
    crates: &compiler::Crates,
    krate_id: ast::CrateId,
    sources: &SourceMap,
) -> MolResult {
    let code = compiler::imports_to_code(crates, krate_id, |id| path_text(sources, id));
    write_output(out, RESOLVE_OUTPUT, &code)?;
    println!("resolve as code written to {RESOLVE_OUTPUT}");
    Ok(())
}

/// Every file, one after the other, each behind a `// file` line with its package and path.
pub fn ast(out: &Path, parsed: &compiler::ParsedCrate, context: &AstContext) -> MolResult {
    let mut code = String::new();
    for parsed_file in &parsed.files {
        code.push_str(&file_header(parsed_file));
        code.push_str(&ast::visualize::file_to_code(
            context.root_crate(),
            &parsed_file.file,
        ));
        code.push('\n');
    }

    write_output(out, AST_OUTPUT, &code)?;
    println!("ast as code written to {AST_OUTPUT}");
    Ok(())
}

pub fn tokens(
    out: &Path,
    parsed: &compiler::ParsedCrate,
    factory: &mut SharedStrFactory,
) -> MolResult {
    let mut faults: Vec<ast::Fault> = vec![];
    let mut token_dump = String::new();
    for parsed_file in &parsed.files {
        token_dump.push_str(&file_header(parsed_file));
        let mut tokens =
            tokenizer::tokens(&parsed_file.source, parsed_file.id, factory, &mut faults)?;
        let list = tokens.to_list(factory, &mut faults)?;
        token_dump.push_str(&tokenizer::visualize::tokens_to_code(&list));
        token_dump.push('\n');
    }

    write_output(out, TOKENS_OUTPUT, &token_dump)?;
    println!("tokens written to {TOKENS_OUTPUT}");
    Ok(())
}

fn file_header(parsed_file: &compiler::ParsedFile) -> String {
    format!(
        "// file {} (package {})\n",
        parsed_file.path.display(),
        parsed_file.package.display()
    )
}

/// Writes `content` to `path` inside the package's output folder.
pub fn write_output(out: &Path, path: &str, content: &str) -> MolResult {
    let pathbuf = out.join(path);
    if let Some(folder) = pathbuf.parent()
        && let Err(err) = std::fs::create_dir_all(folder)
    {
        return Err(MolFault::new_empty_span(MolFaultKind::Reader(
            ast::PathError::new(err, pathbuf),
        )));
    }
    std::fs::write(&pathbuf, content).map_err(|err| {
        MolFault::new_empty_span(MolFaultKind::Reader(ast::PathError::new(err, pathbuf)))
    })
}
