// `Fault` carries a span, a kind and a debug backtrace: boxing it would touch every `?` of the parser, and the error path is cold.
#![allow(clippy::result_large_err)]
//! The front door of the compiler: it finds the source files of a crate, parses all of them, collects the
//! definitions and checks the imports.
//!
//! The layout of a crate is fixed (GRAMMAR 2.1): a crate folder holds `src/` and, next to it, `tests/`. Every
//! folder under them is a package, and every `.sol` or `.gol` file in a folder belongs to that package. `src/` is the
//! root package and needs a `main` or a `lib` file.

mod discover;
mod fault;
mod file_system;
mod parse;
mod standard;
#[cfg(test)]
mod tests;

use std::{collections::HashMap, path::Path};

use ::collect::{DefMap, SourceUnit, collect_crate};
pub use ::resolve::Crates;
pub use ::resolve::visualize::imports_to_code;
use ::resolve::{Attached, Resolver};
use ast::{AstContext, Crate, CrateId};
pub use discover::{Mode, SourceFile};
pub use fault::{CompileFault, DriverFault, DriverFaultKind, DriverFaultTag, PathError};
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
    /// What each checked crate attached, `std` included: the home of the per-crate results of later stages.
    attached: HashMap<CrateId, Attached>,
}
impl Compiler {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            faults: vec![],
            ast_context: AstContext::new(),
            factory: SharedStrFactory::new(),
            crates: Crates::new(),
            attached: HashMap::new(),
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

    /// What `krate` attached to the types it does not own (see [`Attached`]), once the crate was resolved.
    pub fn attached(&self, krate: CrateId) -> Option<&Attached> {
        self.attached.get(&krate)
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
        let root = self.ast_context.root();
        self.parse_crate(root, project.as_ref(), file_system)
    }

    pub fn collect(&mut self, parsed: &ParsedCrate, crate_name: &str) -> DefMap {
        let krate = self.ast_context.root_crate();
        collect_into(krate, parsed, crate_name, &mut self.faults)
    }

    /// Loads the embedded crate `std` as a crate of its own: parsed, collected, registered in [`Crates`] and checked
    /// like any other crate. Load it before the crate that is compiled is resolved, the prelude of `std` is in the
    /// scope of every file.
    pub fn load_standard(&mut self) -> Result<CrateId, CompileFault> {
        // before anything is added: a second load must not leave a parsed crate behind
        if self.crates.by_name(standard::STANDARD_NAME).is_some() {
            let err = resolve::AddCrateError::DuplicateName(standard::STANDARD_NAME.into());
            return Err(CompileFault::Resolve(ResolveFault::new_empty_span(
                ResolveFaultKind::AddCrate(err),
            )));
        }

        let file_system = standard::standard_file_system();
        let krate = self.ast_context.add_crate(Crate::new);

        let parsed = self.parse_crate(krate, Path::new(standard::STANDARD_FOLDER), &file_system);
        let standard = self.ast_context.get_crate(krate)?;
        let def_map = collect_into(standard, &parsed, standard::STANDARD_NAME, &mut self.faults);
        self.check_crate(def_map)?;
        Ok(krate)
    }

    fn parse_crate(
        &mut self,
        krate: CrateId,
        project: &Path,
        file_system: &impl FileSystem,
    ) -> ParsedCrate {
        let parsed = parse::parse_crate_with(
            file_system,
            project,
            self.mode,
            krate,
            &mut self.ast_context,
            &mut self.factory,
            &mut self.faults,
        );

        // the parser writes its faults into the crate; they move to the list of the compiler, the one place
        // faults are kept
        let parser_faults = self
            .ast_context
            .get_crate_mut(krate)
            .map(|krate| std::mem::take(&mut krate.faults))
            .unwrap_or_default();
        self.faults
            .extend(parser_faults.into_iter().map(CompileFault::from));
        parsed
    }

    /// Registers a collected crate and checks it: its imports and where its members attach. The one path of every
    /// crate, `std` included.
    fn check_crate(&mut self, def_map: DefMap) -> Result<CrateId, CompileFault> {
        let krate = def_map.krate();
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

        // `std` attached its members when it was loaded: the crates after it reuse that
        let standard = self
            .crates
            .by_name(standard::STANDARD_NAME)
            .and_then(|standard| self.attached.get(&standard.krate()));
        let attached = resolver.attach_members_with(krate, standard, &mut self.faults);
        self.attached.insert(krate, attached);
        Ok(krate)
    }

    /// Registers the collected crate and checks its imports and members; read the result with
    /// [`Compiler::attached`].
    pub fn resolve(&mut self, def_map: DefMap) -> Result<CrateId, CompileFault> {
        self.check_crate(def_map)
    }
}

fn collect_into(
    krate: &Crate,
    parsed: &ParsedCrate,
    crate_name: &str,
    faults: &mut Vec<CompileFault>,
) -> DefMap {
    let units = parsed.files.iter().map(|file| SourceUnit {
        package: &file.package,
        file: &file.file,
    });
    let (def, collect_faults) = collect_crate(krate, crate_name, units);
    faults.extend(collect_faults.into_iter().map(CompileFault::from));
    def
}
