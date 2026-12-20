//! The front door of the compiler: it finds the source files of a crate, parses all of them, collects the
//! definitions and checks the imports.
//!
//! The layout of a crate is fixed (GRAMMAR 2.1): a crate folder holds `src/` and, next to it, `tests/`. Every
//! folder under them is a package, and every `.sol` file in a folder belongs to that package. `src/` is the
//! root package and needs a `main.sol` or a `lib.sol`.

mod discover;
mod fault;
mod file_system;
mod parse;
#[cfg(test)]
mod tests;

use std::path::Path;

use ::collect::{DefMap, SourceUnit, collect_crate};
pub use ::resolve::Crates;
pub use ::resolve::visualize::imports_to_code;
use ::resolve::{Attached, Resolver};
use ast::{AstContext, CrateId};
pub use discover::{Mode, SourceFile};
pub use fault::{CompileFault, DriverFault, DriverFaultKind};
pub use file_system::{DiskFileSystem, Entry, EntryKind, FileSystem, MemoryFileSystem};
pub use parse::{ParsedCrate, ParsedFile};
use resolve::{ResolveFault, ResolveFaultKind};
use utils::{collections::shared_str::SharedStrFactory, fault::Faultable};

pub struct Compiler {
    mode: Mode,
    ast_context: AstContext,
    faults: Vec<CompileFault>,
    factory: SharedStrFactory,
    crates: Crates,
}
impl Compiler {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            faults: vec![],
            ast_context: AstContext::new(),
            factory: SharedStrFactory::new(),
            crates: Crates::new(),
        }
    }

    pub fn faults(&self) -> &[CompileFault] {
        &self.faults
    }

    /// The context the files are parsed into: it knows the files and their faults.
    pub fn ast_context(&self) -> &AstContext {
        &self.ast_context
    }

    pub fn crates(&self) -> &Crates {
        &self.crates
    }

    pub fn shared_str_factory_mut(&mut self) -> &mut SharedStrFactory {
        &mut self.factory
    }

    pub fn parse(&mut self, project: impl AsRef<Path>) -> ParsedCrate {
        self.parse_with(project, &DiskFileSystem)
    }

    pub fn parse_with(
        &mut self,
        project: impl AsRef<Path>,
        file_system: &impl FileSystem,
    ) -> ParsedCrate {
        let known = self.ast_context.root_crate().faults.len();
        let parsed = parse::parse_crate_with(
            file_system,
            project.as_ref(),
            self.mode,
            &mut self.ast_context,
            &mut self.factory,
            &mut self.faults,
        );

        // the parser writes its faults into the crate, the compiler reports them with the others
        let parser_faults = &self.ast_context.root_crate().faults[known..];
        self.faults
            .extend(parser_faults.iter().cloned().map(CompileFault::from));
        parsed
    }

    pub fn collect(&mut self, parsed: &ParsedCrate, crate_name: &str) -> DefMap {
        let units = parsed.files.iter().map(|file| SourceUnit {
            package: &file.package,
            file: &file.file,
        });
        let (def, collect_faults) = collect_crate(self.ast_context.root_crate(), crate_name, units);
        self.faults
            .extend(collect_faults.into_iter().map(CompileFault::from));
        def
    }

    pub fn resolve(&mut self, def_map: DefMap, krate: CrateId) -> Result<Attached, CompileFault> {
        self.crates.add(def_map).map_err(|err| {
            CompileFault::Resolve(ResolveFault::new_empty_span(ResolveFaultKind::AddCrate(
                err,
            )))
        })?;

        let resolver = Resolver::new(&self.crates);
        self.faults.extend(
            resolver
                .check_imports(krate)
                .into_iter()
                .map(CompileFault::from),
        );

        Ok(resolver.attach_members(krate, &mut self.faults))
    }
}
