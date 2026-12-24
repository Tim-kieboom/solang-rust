use std::path::Path;

use ast::AstContext;
use collect::DefMap;
use utils::{
    collections::shared_str::SharedStrFactory,
    span::{FileId, SourceMap},
};

use crate::error::CompileResult;

const HIR_OUTPUT: &str = "visualize/hir.solc";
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

pub fn hir(out: &Path, hir: &hir::Hir, names: &DefMap) -> CompileResult {
    let code = hir::visualize::hir_to_code(hir, names);
    write_output(out, HIR_OUTPUT, &code)?;
    println!("collect as code written to {HIR_OUTPUT}");
    Ok(())
}

pub fn collect(out: &Path, def_map: &DefMap, sources: &SourceMap) -> CompileResult {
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
) -> CompileResult {
    let code = compiler::imports_to_code(crates, krate_id, |id| path_text(sources, id));
    write_output(out, RESOLVE_OUTPUT, &code)?;
    println!("resolve as code written to {RESOLVE_OUTPUT}");
    Ok(())
}

/// Every file, one after the other, each behind a `// file` line with its package and path.
pub fn ast(out: &Path, parsed: &compiler::ParsedCrate, context: &AstContext) -> CompileResult {
    let mut code = String::new();
    for parsed_file in parsed.files() {
        code.push_str(&file_header(parsed_file));
        let krate = context.get_crate(parsed.krate())?;
        code.push_str(&ast::visualize::file_to_code(krate, parsed_file.file()));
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
) -> CompileResult {
    // the lexer faults of these files were reported when the files were parsed: this second pass only prints
    let mut faults: Vec<compiler::CompileFault> = vec![];
    let mut token_dump = String::new();
    for parsed_file in parsed.files() {
        token_dump.push_str(&file_header(parsed_file));
        let list = tokenizer::tokens(parsed_file.source(), parsed_file.id(), factory, &mut faults);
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
        parsed_file.path().display(),
        parsed_file.package().display()
    )
}

/// Writes `content` to `path` inside the package's output folder.
pub fn write_output(out: &Path, path: &str, content: &str) -> CompileResult {
    let pathbuf = out.join(path);
    if let Some(folder) = pathbuf.parent()
        && let Err(err) = std::fs::create_dir_all(folder)
    {
        return Err(compiler::PathError::new(err, pathbuf).into());
    }
    std::fs::write(&pathbuf, content).map_err(|err| compiler::PathError::new(err, pathbuf).into())
}
