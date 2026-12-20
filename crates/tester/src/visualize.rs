use ast::GlobalContext;
use collect::DefMap;
use utils::{collections::shared_str::SharedStrFactory, fault::Faultable};

use crate::{
    MOL_PROJECT_PATH,
    error::{MolFault, MolFaultKind, MolResult},
};

const AST_OUTPUT: &str = "output/visualize/ast.solc";
const TOKENS_OUTPUT: &str = "output/visualize/tokens.solc";
const COLLECT_OUTPUT: &str = "output/visualize/collect.solc";
const RESOLVE_OUTPUT: &str = "output/visualize/resolve.solc";

pub fn collect(def_map: &DefMap, krate: &ast::Crate) -> MolResult {
    let code = collect::visualize::map_to_code(def_map, |id| {
        krate.files.force_get(id).to_string_lossy().to_string()
    });
    write_output(COLLECT_OUTPUT, &code)?;
    println!("collect as code written to {COLLECT_OUTPUT}");
    Ok(())
}

pub fn resolve(crates: &compiler::Crates, krate_id: ast::CrateId, krate: &ast::Crate) -> MolResult {
    let code = compiler::imports_to_code(crates, krate_id, |id| {
        krate.files.force_get(id).to_string_lossy().to_string()
    });
    write_output(RESOLVE_OUTPUT, &code)?;
    println!("resolve as code written to {RESOLVE_OUTPUT}");
    Ok(())
}

/// Every file, one after the other, each behind a `// file` line with its package and path.
pub fn ast(parsed: &compiler::ParsedCrate, context: &GlobalContext) -> MolResult {
    let mut code = String::new();
    for parsed_file in &parsed.files {
        code.push_str(&file_header(parsed_file));
        code.push_str(&ast::visualize::file_to_code(
            context.root_crate(),
            &parsed_file.file,
        ));
        code.push('\n');
    }

    write_output(AST_OUTPUT, &code)?;
    println!("ast as code written to {AST_OUTPUT}");
    Ok(())
}

pub fn tokens(
    parsed: &compiler::ParsedCrate,
    factory: &mut SharedStrFactory,
    krate: &mut ast::Crate,
) -> MolResult {
    let mut token_dump = String::new();
    for parsed_file in &parsed.files {
        token_dump.push_str(&file_header(parsed_file));
        let faults = &mut krate.faults;
        let mut tokens = tokenizer::tokens(&parsed_file.source, parsed_file.id, factory, faults)?;
        let list = tokens.to_list(factory, faults)?;
        token_dump.push_str(&tokenizer::visualize::tokens_to_code(&list));
        token_dump.push('\n');
    }

    write_output(TOKENS_OUTPUT, &token_dump)?;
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

fn write_output(path: &str, content: &str) -> MolResult {
    let mut pathbuf = MOL_PROJECT_PATH.clone();
    pathbuf.push(path);
    if let Some(folder) = pathbuf.parent() {
        if let Err(err) = std::fs::create_dir_all(folder) {
            return Err(MolFault::new_empty_span(MolFaultKind::Reader(
                ast::PathError::new(err, pathbuf),
            )));
        }
    }
    std::fs::write(&pathbuf, content).map_err(|err| {
        MolFault::new_empty_span(MolFaultKind::Reader(ast::PathError::new(err, pathbuf)))
    })
}
