use std::path::Path;

use ast::{AstContext, CrateId};
use utils::{
    collections::shared_str::SharedStrFactory,
    span::{FileId, SourceMap},
};

use crate::error::CompileResult;

const THIR_OUTPUT: &str = "visualize/thir.solc";
const MIR_OUTPUT: &str = "visualize/mir.solc";
const MONO_OUTPUT: &str = "visualize/mirMono.solc";
const LAYOUT_OUTPUT: &str = "visualize/layout.solc";
const HIR_OUTPUT: &str = "visualize/hir.solc";
const AST_OUTPUT: &str = "visualize/ast.solc";
const TOKENS_OUTPUT: &str = "visualize/tokens.solc";
const COLLECT_OUTPUT: &str = "visualize/collect.solc";
const RESOLVE_OUTPUT: &str = "visualize/resolve.solc";
const LLVM_OUTPUT: &str = "visualize/llvm.ll";
const LLVM_OPTIMIZED_OUTPUT: &str = "visualize/llvmOptimized.ll";
const ASM_OUTPUT: &str = "visualize/asm.s";
const ASM_OPTIMIZED_OUTPUT: &str = "visualize/asmOptimized.s";

/// The path of a file for the printouts.
fn path_text(sources: &SourceMap, id: FileId) -> String {
    sources
        .get(id)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The definition names of every crate: a name of the crate being printed is short, one of another crate has its
/// path (`std.prelude.max`).
struct CrateNames<'a> {
    crates: &'a compiler::Crates,
    current: ast::CrateId,
}

impl hir::visualize::DefinitionNames for CrateNames<'_> {
    fn name_of(&self, def: collect::DefId) -> String {
        let Some(map) = self.crates.get(def.krate()) else {
            return format!("<def {}>", def.index());
        };
        match (map.definition(def), map.path(def)) {
            (Some(definition), _) if def.krate() == self.current => definition.name().to_string(),
            (_, Some(path)) => path.to_string(),
            (Some(definition), None) => definition.name().to_string(),
            (None, None) => format!("<def {}>", def.index()),
        }
    }
}

pub fn compiled(
    out: &Path,
    root: CrateId,
    compiler: &compiler::Compiler,
) -> Option<impl Iterator<Item = compiler::CompileFault>> {
    let data = compiler.crate_data(root)?;

    let context = compiler.ast_context();
    let sources = context.sources();
    let crates = compiler.crates();
    let parsed = data.parsed();
    let results = [
        tokens(out, parsed, &mut SharedStrFactory::new()),
        ast(out, parsed, context),
        collect(out, crates, sources),
        resolve(out, crates, sources),
        hir(out, compiler),
        thir(out, root, compiler),
        mir(out, root, compiler),
        mir_mono(out, root, compiler),
        layout(out, root, compiler),
        llvm_code(out, root, compiler),
    ];

    Some(results.into_iter().flat_map(|res| res.err()))
}

/// `output/faults.log`: every fault of the run, without colour. The file exists only when there are faults;
/// a clean run removes the one an earlier run left.
pub fn write_fault_log(
    out: &Path,
    compiler: &compiler::Compiler,
    files: &utils::span::SourceMap,
) -> CompileResult {
    let log = out.join("faults.log");
    if compiler.faults().is_empty() {
        let _ = std::fs::remove_file(&log);
        return Ok(());
    }

    let text: Vec<String> = compiler
        .faults()
        .iter()
        .map(|fault| fault.display(files, crate::LOG_MODE).to_string())
        .collect();

    write_output(out, "faults.log", &text.join("\n\n"))
}

/// The `DefMap` of every crate, `std` first, each behind a `// crate` line.
fn collect(out: &Path, crates: &compiler::Crates, sources: &SourceMap) -> CompileResult {
    let mut code = String::new();
    for map in crates.iter() {
        code.push_str(&collect::visualize::map_to_code(map, |id| {
            path_text(sources, id)
        }));
        code.push('\n');
    }

    write_output(out, COLLECT_OUTPUT, &code)?;
    Ok(())
}

/// The HIR of every crate, `std` first, each behind a `// crate` line. A crate without lowered items says so.
fn hir(out: &Path, compiler: &compiler::Compiler) -> CompileResult {
    let crates = compiler.crates();
    let mut code = String::new();
    for map in crates.iter() {
        code.push_str(&format!("// crate {}\n", &**map.crate_name()));
        match compiler.crate_data(map.krate()).map(|data| data.hir()) {
            Some(hir) if hir.items().next().is_some() => {
                let names = CrateNames {
                    crates,
                    current: map.krate(),
                };
                code.push_str(&hir::visualize::hir_to_code(hir, &names));
            }
            _ => code.push_str("// nothing lowered\n"),
        }
        code.push('\n');
    }

    write_output(out, HIR_OUTPUT, &code)?;
    Ok(())
}

/// The typed items, bodies and default values of the compiled crate. `std` is not typed.
fn thir(out: &Path, root: CrateId, compiler: &compiler::Compiler) -> CompileResult {
    let Some(data) = compiler.crate_data(root) else {
        return Ok(());
    };
    let thir = data.thir();
    let mut code = thir::visualize::thir_to_code(thir, compiler.crates());
    code.push('\n');
    code.push_str(&thir::visualize::bodies_to_code(thir, compiler.crates()));

    write_output(out, THIR_OUTPUT, &code)?;
    Ok(())
}

fn mir(out: &Path, root: CrateId, compiler: &compiler::Compiler) -> CompileResult {
    let Some(data) = compiler.crate_data(root) else {
        return Ok(());
    };
    let mir = data.mir();
    let code = mir::visualize::mir_to_code(mir, compiler.crates());

    write_output(out, MIR_OUTPUT, &code)?;
    Ok(())
}

/// The program that runs `main`. Without one, the printout an earlier run left is removed.
fn mir_mono(out: &Path, root: CrateId, compiler: &compiler::Compiler) -> CompileResult {
    let Some(code) = compiler.monomorphized_to_code(root) else {
        let _ = std::fs::remove_file(out.join(MONO_OUTPUT));
        return Ok(());
    };

    write_output(out, MONO_OUTPUT, &code)
}

/// The LLVM code and the assembly of the program that runs `main`, with the `llvm` feature: as the backend writes
/// it, and what the optimization of the executable makes of it. Without a program, the printouts an earlier run
/// left are removed; what the backend cannot compile is said when the executable is built.
#[cfg(feature = "llvm")]
fn llvm_code(out: &Path, root: CrateId, compiler: &compiler::Compiler) -> CompileResult {
    use compiler::Optimization::{Full, None as Unoptimized};

    let printouts = [
        (Unoptimized, LLVM_OUTPUT, ASM_OUTPUT),
        (Full, LLVM_OPTIMIZED_OUTPUT, ASM_OPTIMIZED_OUTPUT),
    ];
    for (optimization, code_file, assembly_file) in printouts {
        // the code and the assembly from one module, built and optimized once
        match compiler.llvm_texts(root, optimization) {
            Some(Ok(texts)) => {
                write_output(out, code_file, &texts.code)?;
                write_output(out, assembly_file, &texts.assembly)?;
            }
            Some(Err(_)) if optimization == Unoptimized => {
                // the code as the backend writes it shows also what LLVM would not accept
                match compiler.llvm_code(root, optimization) {
                    Some(Ok(code)) => write_output(out, code_file, &code)?,
                    _ => {
                        let _ = std::fs::remove_file(out.join(code_file));
                    }
                }
                let _ = std::fs::remove_file(out.join(assembly_file));
            }
            _ => {
                let _ = std::fs::remove_file(out.join(code_file));
                let _ = std::fs::remove_file(out.join(assembly_file));
            }
        }
    }
    Ok(())
}

/// Without the feature, the printouts an earlier run left are removed.
#[cfg(not(feature = "llvm"))]
fn llvm_code(out: &Path, _root: CrateId, _compiler: &compiler::Compiler) -> CompileResult {
    for file in [
        LLVM_OUTPUT,
        LLVM_OPTIMIZED_OUTPUT,
        ASM_OUTPUT,
        ASM_OPTIMIZED_OUTPUT,
    ] {
        let _ = std::fs::remove_file(out.join(file));
    }
    Ok(())
}

fn layout(out: &Path, root: CrateId, compiler: &compiler::Compiler) -> CompileResult {
    let Some(data) = compiler.crate_data(root) else {
        return Ok(());
    };
    let code = layout::visualize::layout_to_code(
        data.layouts(),
        data.thir(),
        data.mir(),
        compiler.crates(),
    );

    write_output(out, LAYOUT_OUTPUT, &code)?;
    Ok(())
}

/// The imports of every crate, `std` first.
fn resolve(out: &Path, crates: &compiler::Crates, sources: &SourceMap) -> CompileResult {
    let mut code = String::new();
    for map in crates.iter() {
        code.push_str(&compiler::imports_to_code(crates, map.krate(), |id| {
            path_text(sources, id)
        }));
        code.push('\n');
    }

    write_output(out, RESOLVE_OUTPUT, &code)?;
    Ok(())
}

/// Every file, one after the other, each behind a `// file` line with its package and path.
fn ast(out: &Path, parsed: &compiler::ParsedCrate, context: &AstContext) -> CompileResult {
    let mut code = String::new();
    for parsed_file in parsed.files() {
        code.push_str(&file_header(parsed_file));
        let krate = context.get_crate(parsed.krate())?;
        code.push_str(&ast::visualize::file_to_code(krate, parsed_file.file()));
        code.push('\n');
    }

    write_output(out, AST_OUTPUT, &code)?;
    Ok(())
}

fn tokens(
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
fn write_output(out: &Path, path: &str, content: &str) -> CompileResult {
    let pathbuf = out.join(path);
    if let Some(folder) = pathbuf.parent()
        && let Err(err) = std::fs::create_dir_all(folder)
    {
        return Err(compiler::PathError::new(err, pathbuf).into());
    }
    std::fs::write(&pathbuf, content).map_err(|err| compiler::PathError::new(err, pathbuf).into())
}
