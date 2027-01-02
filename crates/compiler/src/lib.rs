// `Fault` carries a span, a kind and a debug backtrace: boxing it would touch every `?` of the parser, and the error path is cold.
#![allow(clippy::result_large_err)]
//! The front door of the compiler: it finds the source files of a crate, parses all of them, collects the
//! definitions and checks the imports.
//!
//! The layout of a crate is fixed (GRAMMAR 2.1): a crate folder holds `src/` and, next to it, `tests/`. Every
//! folder under them is a package, and every `.sol` or `.gol` file in a folder belongs to that package. `src/` is the
//! root package and needs a `main` or a `lib` file.

mod conditional;
mod const_eval;
mod continued_line;
mod counts;
mod discover;
#[cfg(feature = "llvm")]
mod executable;
mod explain;
mod fault;
mod file_system;
mod lang;
mod parse;
mod per_body;
mod standard;
mod test_runner;
#[cfg(test)]
mod tests;
mod timings;

use faults::{FaultMode, Faultable};
use std::path::Path;
use std::time::Instant;

pub use crate::counts::Counts;
use crate::lang::{Lang, LangItems};
pub use crate::test_runner::{Test, TestRun};
pub use crate::timings::{Stage, Timings};
use ::collect::{DefMap, Namespace, SourceUnit, collect_crate};
pub use ::resolve::Crates;
pub use ::resolve::visualize::imports_to_code;
use ::resolve::{Attached, Resolver};
use ::typeck::{FormatItems, LanguageItems, Program, SliceItems, TypeFaultTag};
use ast::{AstContext, Crate, CrateId, Visibility};
pub use const_eval::{ConstFault, ConstFaultKind, ConstFaultTag};
pub use discover::{Mode, SourceFile};
#[cfg(feature = "llvm")]
pub use executable::BuildError;
pub use explain::{Explanation, explain, explanations};
pub use fault::{CompileFault, DriverFault, DriverFaultKind, DriverFaultTag, PathError};
pub use file_system::{DiskFileSystem, Entry, EntryKind, FileSystem, MemoryFileSystem};
pub use interpreter::{Leftover, RunError};
#[cfg(feature = "llvm")]
pub use llvm::Optimization;
pub use mir::AssertKind;
pub use parse::{ParsedCrate, ParsedFile};
use resolve::{ResolveFault, ResolveFaultKind};
pub use standard::{STANDARD_FOLDER, STANDARD_NAME, standard_sources};
use utils::collections::{shared_str::SharedStrFactory, vec_map::VecMap};
use utils::span::Span;
use vocab::InternalType;
pub use vocab::{Endianness, PointerWidth, Target};

pub struct Compiler {
    mode: Mode,
    target: Target,
    /// see [`interpreter::Program::step_limit`]
    step_limit: u64,
    /// see [`Compiler::with_standard_checked`]
    check_standard: bool,
    /// keep what is not built yet in `std` among the faults, see [`Compiler::faults_of_standard`]
    show_unbuilt: bool,
    ast_context: AstContext,
    faults: Vec<CompileFault>,
    factory: SharedStrFactory,
    crates: Crates,
    timings: Timings,
    counter: counts::Counter,
    /// the values that were worked out for the type checker, of every compiled crate
    values: typeck::ConstValues,
    /// What the stages made of each compiled crate, `std` included.
    data: VecMap<CrateId, CrateData>,
    /// what `std` marks for the compiler
    lang: LangItems,
}

/// A template and the types of its crate it is wanted for.
type Wanted = (collect::DefId, Box<[thir::TypeId]>);

/// A monomorphized program and the layouts of its types.
#[derive(Debug)]
struct Concrete {
    program: mono::Program,
    layouts: layout::CrateLayouts,
}

/// What the compiler keeps of one crate, next to its `DefMap` (in [`Crates`], which the resolver needs by name)
/// and its syntax tree (in the [`AstContext`]). The per-item queries of the later slices (`typeOf`, `hir`, ..) go
/// here.
#[derive(Debug)]
pub struct CrateData {
    parsed: ParsedCrate,
    attached: Attached,
    hir: hir::Hir,
    thir: thir::Thir,
    mir: mir::Mir,
    layouts: layout::CrateLayouts,
    /// what `main` reaches, of a crate that compiled without errors
    concrete: Option<Concrete>,
}

impl CrateData {
    /// The files of the crate as they were read and parsed.
    pub fn parsed(&self) -> &ParsedCrate {
        &self.parsed
    }

    /// What the crate attached to the types it does not own (see [`Attached`]).
    pub fn attached(&self) -> &Attached {
        &self.attached
    }

    /// The functions of the crate, lowered to the HIR.
    pub fn hir(&self) -> &hir::Hir {
        &self.hir
    }

    /// The typed items and bodies.
    pub fn thir(&self) -> &thir::Thir {
        &self.thir
    }

    /// The function bodies lowered from the THIR, those that can be.
    pub fn mir(&self) -> &mir::Mir {
        &self.mir
    }

    /// The layouts of the types of the crate for the target.
    pub fn layouts(&self) -> &layout::CrateLayouts {
        &self.layouts
    }
}

impl Compiler {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            target: Target::default(),
            step_limit: interpreter::STEP_LIMIT,
            check_standard: false,
            show_unbuilt: false,
            faults: vec![],
            ast_context: AstContext::new(),
            factory: SharedStrFactory::new(),
            crates: Crates::new(),
            timings: Timings::default(),
            counter: counts::Counter::default(),
            values: Default::default(),
            data: VecMap::new(),
            lang: LangItems::default(),
        }
    }

    /// How long the stages took so far.
    pub fn timings(&self) -> Timings {
        self.timings
    }

    /// What the stages did so far, counted.
    pub fn counts(&self) -> Counts {
        self.counter.counts()
    }

    /// Compiles for `target` instead of the default, a 64-bit one.
    pub fn with_target(mut self, target: Target) -> Self {
        self.target = target;
        self
    }

    /// Ends a run of `main` after `step_limit` blocks instead of the default.
    pub fn with_step_limit(mut self, step_limit: u64) -> Self {
        self.step_limit = step_limit;
        self
    }

    /// Checks `std` for moves and borrows too, as its own tests do. Without it they are left out when `std` is
    /// loaded: a test holds `std` free of such faults, so they tell a crate that uses it nothing.
    pub fn with_standard_checked(mut self) -> Self {
        self.check_standard = true;
        self
    }

    pub fn faults(&self) -> &[CompileFault] {
        &self.faults
    }

    /// The faults that are errors: a warning stops nothing.
    pub fn error_count(&self) -> usize {
        self.faults
            .iter()
            .filter(|fault| fault.mode() == FaultMode::Error)
            .count()
    }

    /// The context the files are parsed into: it knows the files and their faults.
    pub fn ast_context(&self) -> &AstContext {
        &self.ast_context
    }

    pub fn crate_datas(&self) -> &VecMap<CrateId, CrateData> {
        &self.data
    }

    pub fn crates(&self) -> &Crates {
        &self.crates
    }

    /// The program that runs the `main` of `krate`, printed: only what `main` reaches, generic code once for each
    /// set of types. `None` when the crate has no program, as with faults or without a `main`.
    pub fn monomorphized_to_code(&self, krate: CrateId) -> Option<String> {
        let program = &self.data.get(krate)?.concrete.as_ref()?.program;
        Some(mir::visualize::instances_to_code(
            program.bodies(),
            program.types(),
            &self.crates,
        ))
    }

    /// What was made of `krate`, once it was compiled.
    pub fn crate_data(&self, krate: CrateId) -> Option<&CrateData> {
        self.data.get(krate)
    }

    /// Runs `main` of `krate`, a crate that compiled without errors, and writes what it prints to `output`, what it
    /// writes to the error stream to `errors`.
    /// `None` when its root package has no `main`, or when it was not compiled far enough to run.
    pub fn run_main(
        &self,
        krate: CrateId,
        output: &mut dyn std::io::Write,
        errors: &mut dyn std::io::Write,
    ) -> Option<Result<Leftover, RunError>> {
        let concrete = self.data.get(krate)?.concrete.as_ref()?;
        let program = interpreter::Program {
            program: &concrete.program,
            layouts: &concrete.layouts,
            target: self.target,
            step_limit: self.step_limit,
            backends: &[],
        };
        let finished = interpreter::run(program, output, errors);
        Some(finished.map(|finished| {
            self.counter.steps(finished.steps);
            finished.leftover
        }))
    }

    /// Writes the object file of the program that runs `main` of `krate`. `None` as for [`Compiler::run_main`].
    #[cfg(feature = "llvm")]
    pub fn emit_main(
        &self,
        krate: CrateId,
        optimization: Optimization,
        object: &std::path::Path,
    ) -> Option<Result<(), llvm::CodegenError>> {
        Some(llvm::compile(
            self.llvm_program(krate)?,
            optimization,
            object,
        ))
    }

    /// The LLVM code of that program as text. `None` as for [`Compiler::run_main`].
    #[cfg(feature = "llvm")]
    pub fn llvm_code(
        &self,
        krate: CrateId,
        optimization: Optimization,
    ) -> Option<Result<String, llvm::CodegenError>> {
        Some(llvm::code(self.llvm_program(krate)?, optimization))
    }

    /// The assembly of that program as text. `None` as for [`Compiler::run_main`].
    #[cfg(feature = "llvm")]
    pub fn assembly(
        &self,
        krate: CrateId,
        optimization: Optimization,
    ) -> Option<Result<String, llvm::CodegenError>> {
        Some(llvm::assembly(self.llvm_program(krate)?, optimization))
    }

    /// Both, from one module: what the printouts of the tester show. `None` as for [`Compiler::run_main`].
    #[cfg(feature = "llvm")]
    pub fn llvm_texts(
        &self,
        krate: CrateId,
        optimization: Optimization,
    ) -> Option<Result<llvm::Texts, llvm::CodegenError>> {
        Some(llvm::texts(self.llvm_program(krate)?, optimization))
    }

    #[cfg(feature = "llvm")]
    fn llvm_program(&self, krate: CrateId) -> Option<llvm::Program<'_>> {
        let concrete = self.data.get(krate)?.concrete.as_ref()?;
        Some(llvm::Program {
            program: &concrete.program,
            layouts: &concrete.layouts,
            crates: &self.crates,
            target: self.target,
            show_result: false,
        })
    }

    /// The `main` of the root package of `krate`.
    fn main_of(&self, krate: CrateId) -> Option<collect::DefId> {
        let map = self.crates.get(krate)?;
        let root = map.root_package()?;
        map.named(root, Namespace::Value, "main").first().copied()
    }

    /// What reports the result of the `main` of `krate`, when that returns a `Res`.
    fn report_of(&self, krate: CrateId) -> Option<mono::Report> {
        let error = self.data.get(krate)?.thir().main_error()?;
        let function = self.lang.get(Lang::ReportMain)?;
        Some(mono::Report {
            function,
            krate,
            error,
        })
    }

    /// What `main` of `krate` reaches among the bodies that are typed.
    fn reached_program(&mut self, krate: CrateId, entry: collect::DefId) -> Option<mono::Program> {
        let report = match self.main_of(krate) {
            Some(main) if main == entry => self.report_of(krate),
            _ => None,
        };
        let sources = self
            .data
            .values()
            .map(|data| mono::Source {
                mir: data.mir(),
                thir: data.thir(),
            })
            .collect::<Vec<_>>();
        match mono::monomorphize(
            &sources,
            &self.crates,
            mir::FunctionRef::plain(entry),
            report,
            self.standard_items(),
        ) {
            Ok(program) => {
                self.counter.instances(program.instantiated());
                self.counter.drop_lookups(program.drop_lookups());
                Some(program)
            }
            Err(fault) => {
                self.faults.push(fault.into());
                None
            }
        }
    }

    /// Types the instances of templates that `program` reaches and has no body for, and builds the MIR of
    /// their crates again. `false` when one of them has a fault.
    fn type_instances(&mut self, program: &mono::Program) -> bool {
        let mut crates: Vec<_> = program
            .missing()
            .iter()
            .map(|missing| missing.function.krate())
            .collect();
        crates.sort();
        crates.dedup();
        for krate in crates {
            let Some(mut data) = self.data.remove(krate) else {
                return false;
            };
            let typed = self.type_instances_of(krate, &mut data, program);
            self.data.insert(krate, data);
            if !typed {
                return false;
            }
        }
        true
    }

    fn type_instances_of(
        &mut self,
        krate: CrateId,
        data: &mut CrateData,
        program: &mono::Program,
    ) -> bool {
        let first = self.faults.len();
        let errors = self.error_count();
        let mut thir = data.thir.clone();
        let wanted: Vec<_> = program
            .missing()
            .iter()
            .filter(|missing| missing.function.krate() == krate)
            .map(|missing| {
                let generics = missing
                    .generics
                    .iter()
                    .map(|generic| thir.import(program.types(), *generic))
                    .collect::<Box<[_]>>();
                (missing, generics)
            })
            .collect();
        // one that is typed and still missed would be asked for without end
        let again = wanted.iter().any(|(missing, generics)| {
            thir.instances()
                .iter()
                .any(|it| it.def == missing.function && it.arguments == *generics)
        });
        if again {
            return false;
        }
        let mut clock = Instant::now();
        let thir = self.type_check_instances(krate, data, thir, &wanted);
        self.timings.lap(Stage::TypeCheck, &mut clock);
        if self.error_count() != errors {
            return false;
        }
        let name = self
            .crates
            .get(krate)
            .map(|map| map.crate_name().to_string());
        let name = name.unwrap_or_default();
        let items = per_body::Items::of(&data.hir);
        let mir = self.build_mir(&name, &thir, &items, first);
        clock = Instant::now();
        data.layouts = self.lay_out(&thir, &mir);
        self.timings.lap(Stage::Layout, &mut clock);
        data.mir = mir;
        data.thir = thir;
        self.error_count() == errors
    }

    /// The program that `entry`, a function of `krate`, reaches, with the layouts of its types.
    fn monomorphize(&mut self, krate: CrateId, entry: collect::DefId) -> Option<Concrete> {
        let program = loop {
            let program = self.reached_program(krate, entry)?;
            if program.missing().is_empty() {
                break program;
            }
            self.counter.round();
            if !self.type_instances(&program) {
                return None;
            }
        };
        let (layouts, faults) =
            layout::lay_out_types(&program, program.types(), &self.crates, self.target);
        self.faults
            .extend(faults.into_iter().map(CompileFault::from));
        Some(Concrete { program, layouts })
    }

    /// What `krate` attached to the types it does not own (see [`Attached`]), once the crate was compiled.
    pub fn attached(&self, krate: CrateId) -> Option<&Attached> {
        self.data.get(krate).map(CrateData::attached)
    }

    /// Compiles the crate called `name` in `crate_folder` of the disk: parse, collect, check imports and members.
    /// The faults of every step are in [`Compiler::faults`]; the error is for a crate that cannot be registered.
    pub fn compile_crate(
        &mut self,
        name: &str,
        crate_folder: impl AsRef<Path>,
    ) -> Result<CrateId, CompileFault> {
        self.compile_crate_with(name, crate_folder, &DiskFileSystem)
    }

    /// [`Compiler::compile_crate`] over any [`FileSystem`].
    pub fn compile_crate_with(
        &mut self,
        name: &str,
        crate_folder: impl AsRef<Path>,
        file_system: &impl FileSystem,
    ) -> Result<CrateId, CompileFault> {
        self.compile_in(name, crate_folder.as_ref(), file_system)
    }

    /// Loads the embedded crate `std` as a crate of its own, through the same steps as any other crate. Load it
    /// before the crate that is compiled, the prelude of `std` is in the scope of every file.
    pub fn load_standard(&mut self) -> Result<CrateId, CompileFault> {
        let file_system = standard::standard_file_system();
        self.compile_in(
            standard::STANDARD_NAME,
            Path::new(standard::STANDARD_FOLDER),
            &file_system,
        )
    }

    /// `std` compiled on its own, for a program of `krate` that could not be built or run: the faults of it
    /// that say why, which the compile of the program does not. Those are the moves and borrows of `std`, and
    /// what is not built yet in a function that the program calls.
    pub fn faults_of_standard(&self, krate: CrateId) -> Self {
        self.faults_of_standard_in(krate, &standard::standard_file_system())
    }

    /// [`Compiler::faults_of_standard`] for the run of a test, which has its own program.
    pub fn faults_behind_test(&self, run: &TestRun) -> Self {
        self.faults_behind_test_in(run, &standard::standard_file_system())
    }

    /// [`Compiler::faults_behind_test`], over the files of `std` that `file_system` has.
    pub(crate) fn faults_behind_test_in(
        &self,
        run: &TestRun,
        file_system: &impl FileSystem,
    ) -> Self {
        self.checked_standard(&run.bodiless, file_system)
    }

    /// [`Compiler::faults_of_standard`], over the files of `std` that `file_system` has.
    pub(crate) fn faults_of_standard_in(
        &self,
        krate: CrateId,
        file_system: &impl FileSystem,
    ) -> Self {
        let concrete = self.data.get(krate).and_then(|data| data.concrete.as_ref());
        let bodiless = concrete.map_or(&[][..], |concrete| concrete.program.bodiless());
        self.checked_standard(bodiless, file_system)
    }

    /// `std` compiled on its own, for a program that calls the functions in `bodiless`, which have no code.
    fn checked_standard(&self, bodiless: &[collect::DefId], file_system: &impl FileSystem) -> Self {
        let mut checked = Self::new(self.mode).with_standard_checked();
        checked.show_unbuilt = true;
        let folder = Path::new(standard::STANDARD_FOLDER);
        if let Err(fault) = checked.compile_in(standard::STANDARD_NAME, folder, file_system) {
            checked.faults.push(fault);
        }
        let called: Vec<Span> = bodiless
            .iter()
            .filter_map(|&def| {
                let data = checked.data.get(def.krate())?;
                data.hir.item(def).map(|item| item.span)
            })
            .collect();
        checked.faults.retain(|fault| match fault {
            CompileFault::Type(typed) if typed.kind.tag() == TypeFaultTag::NotYetSupported => {
                called
                    .iter()
                    .any(|&function| is_within(fault.span(), function))
            }
            _ => true,
        });
        checked
    }

    /// The one path of every crate: a new crate, its files parsed into it, collected, registered and checked.
    fn compile_in(
        &mut self,
        name: &str,
        crate_folder: &Path,
        file_system: &impl FileSystem,
    ) -> Result<CrateId, CompileFault> {
        // before anything is added: a second crate of one name must not leave a parsed crate behind
        if self.crates.by_name(name).is_some() {
            let err = resolve::AddCrateError::DuplicateName(name.into());
            return Err(CompileFault::Resolve(ResolveFault::new_empty_span(
                ResolveFaultKind::AddCrate(err),
            )));
        }

        let before = self.error_count();
        let krate = self.ast_context.add_crate(Crate::new);
        let first = self.faults.len();
        let mut clock = Instant::now();
        let parsed = self.parse_crate(krate, crate_folder, file_system);
        self.timings.lap(Stage::Parse, &mut clock);
        let read = self.faults.len();
        let def_map = self.collect(&parsed, name)?;
        self.timings.lap(Stage::Collect, &mut clock);
        let attached = self.check_crate(def_map)?;
        self.timings.lap(Stage::Resolve, &mut clock);
        let hir = self.lower(krate, &parsed, &attached)?;
        self.timings.lap(Stage::Lower, &mut clock);
        if name == standard::STANDARD_NAME {
            self.lang = LangItems::of(&hir);
        }
        // a `main` that a fault kept from being read is not missed as well
        let readable = self.error_count() == before;
        let thir = self.type_check_and_expand(krate, &parsed, &hir, &attached);
        self.define_closures(krate, &thir);
        // what a line that does not parse would have declared is not missed after it
        let items = per_body::Items::of(&hir);
        let later = self.faults.split_off(read);
        let later = items.untouched(later, &self.faults[first..]);
        self.faults.extend(later);
        let found = self.faults.split_off(first);
        self.faults
            .extend(per_body::without_missing_receivers(found));
        continued_line::note(&mut self.faults[first..], self.ast_context.sources());
        if name != standard::STANDARD_NAME {
            self.check_main(krate, &thir, &parsed, readable);
        }
        self.timings.lap(Stage::TypeCheck, &mut clock);
        let mir = self.build_mir(name, &thir, &items, first);
        clock = Instant::now();
        let layouts = self.lay_out(&thir, &mir);
        self.timings.lap(Stage::Layout, &mut clock);
        if name == standard::STANDARD_NAME && !self.show_unbuilt {
            self.hide_what_is_not_built(first);
        }
        let heads = self
            .ast_context
            .get_crate(krate)
            .map(per_body::function_heads);
        let found = self.faults.split_off(first);
        self.faults
            .extend(per_body::shown(found, &heads.unwrap_or_default()));
        self.data.insert(
            krate,
            CrateData {
                parsed,
                attached,
                hir,
                thir,
                mir,
                layouts,
                concrete: None,
            },
        );
        if name != standard::STANDARD_NAME {
            let found = self.evaluate_constants(krate).into_iter();
            let found = items.untouched(found, &self.faults[first..]);
            self.faults.extend(found);
            let warnings = self.zero_limits(krate);
            self.faults.extend(warnings);
            self.timings.lap(Stage::Constants, &mut clock);
        }
        // only a program without errors is run, and only that one has to be concrete
        if self.error_count() == before && name != standard::STANDARD_NAME {
            let timed = self.timings.total();
            clock = Instant::now();
            let concrete = self
                .main_of(krate)
                .and_then(|main| self.monomorphize(krate, main));
            self.timings
                .lap_around(Stage::Monomorphize, &mut clock, timed);
            if let Some(data) = self.data.get_mut(krate) {
                data.concrete = concrete;
            }
        }
        Ok(krate)
    }

    /// The MIR of `thir`, checked for moves and borrows, with its drops written out.
    fn build_mir(
        &mut self,
        name: &str,
        thir: &thir::Thir,
        items: &per_body::Items,
        first: usize,
    ) -> mir::Mir {
        let mut clock = Instant::now();
        self.counter.built(name);
        let (mut mir, faults) = builder::lower_crate(thir);
        // a body with a fault of an earlier stage may stop the builder too: that is no second fault
        if name != standard::STANDARD_NAME {
            let faults = faults.into_iter().map(CompileFault::from);
            let faults = items.untouched(faults, &self.faults[first..]);
            self.faults.extend(faults);
        }
        self.timings.lap(Stage::Mir, &mut clock);
        if name == standard::STANDARD_NAME && !self.check_standard {
            // its drops still need writing out
            let counts = borrowck::elaborate_drops(&mut mir);
            self.counter.moves(counts);
            self.timings.lap(Stage::BorrowCheck, &mut clock);
            return mir;
        }
        // nor is what such a body does with its values; those of `std` always show
        let type_name = |r#type| {
            let mut writer = utils::visualize::Writer::new();
            thir::visualize::write_type(&mut writer, mir.types(), &self.crates, r#type);
            writer.finish()
        };
        let moves = borrowck::check_crate(&mir, &type_name);
        self.counter.moves(moves.counts);
        self.add_checked(name, items, first, moves.faults);
        // the walk of the check decided the drops already
        borrowck::elaborate_checked(&mut mir, moves.drops);
        // the signatures of this crate, then of those that were compiled before it
        let signature_of = |def| {
            let others = self.data.values().map(CrateData::thir);
            std::iter::once(thir)
                .chain(others)
                .find_map(|thir| match thir.item(def) {
                    Some(thir::Item::Function(signature)) => Some(signature),
                    _ => None,
                })
        };
        // a value that was used after it was moved is no second fault
        let borrows = borrowck::check_borrows(&mir, thir, &signature_of);
        self.counter.borrowck_visits(borrows.visits);
        self.add_checked(name, items, first, borrows.faults);
        self.timings.lap(Stage::BorrowCheck, &mut clock);
        mir
    }

    /// Keeps the faults of a check of the bodies of the crate called `name`, whose own start at `first`.
    fn add_checked(
        &mut self,
        name: &str,
        items: &per_body::Items,
        first: usize,
        faults: Vec<borrowck::MoveFault>,
    ) {
        // the copies of a `const for` repeat what is written, and a mistake in it is one
        let mut said = std::collections::HashSet::new();
        let faults = faults
            .into_iter()
            .map(CompileFault::from)
            .filter(|fault| said.insert(format!("{:?} {}", fault.span(), fault.message())));
        let faults = match name == standard::STANDARD_NAME {
            true => faults.collect(),
            false => items.untouched(faults, &self.faults[first..]),
        };
        self.faults.extend(faults);
    }

    /// Drops the `NotYetSupported` type faults from `start` on, which is a place in the list of faults:
    /// `std` is written ahead of the compiler, and what it cannot do with it yet is no fault of the crate that is
    /// compiled. Every other fault stays.
    fn hide_what_is_not_built(&mut self, start: usize) {
        let new = self.faults.split_off(start);
        self.faults
            .extend(new.into_iter().filter(|fault| match fault {
                CompileFault::Type(fault) => fault.kind.tag() != TypeFaultTag::NotYetSupported,
                _ => true,
            }));
    }

    /// Parses the files of `crate_folder` into `krate`.
    fn parse_crate(
        &mut self,
        krate: CrateId,
        crate_folder: &Path,
        file_system: &impl FileSystem,
    ) -> ParsedCrate {
        parse::parse_crate_with(
            file_system,
            crate_folder,
            self.mode,
            krate,
            &mut self.ast_context,
            &mut self.factory,
            &mut self.faults,
        )
    }

    /// Records the definitions of a parsed crate.
    fn collect(&mut self, parsed: &ParsedCrate, name: &str) -> Result<DefMap, CompileFault> {
        let krate = self.ast_context.get_crate(parsed.krate())?;
        Ok(collect_into(krate, parsed, name, &mut self.faults))
    }

    /// Lowers the functions of a checked crate to the HIR.
    fn lower(
        &mut self,
        krate: CrateId,
        parsed: &ParsedCrate,
        attached: &Attached,
    ) -> Result<hir::Hir, CompileFault> {
        let syntax = self.ast_context.get_crate(krate)?;
        let files: Vec<_> = parsed
            .files
            .iter()
            .map(|file| lowering::SourceFile {
                package: &file.package,
                file: &file.file,
            })
            .collect();
        let (hir, faults) = lowering::lower_crate(syntax, &files, &self.crates, attached);
        self.faults
            .extend(faults.into_iter().map(CompileFault::from));
        self.define_nested(krate, &hir);
        Ok(hir)
    }

    /// Collect does not read bodies, so the functions declared inside them are named once they are lowered.
    fn define_nested(&mut self, krate: CrateId, hir: &hir::Hir) {
        let Some(map) = self.crates.get_mut(krate) else {
            return;
        };
        for item in hir.items() {
            if let hir::ItemKind::Function(function) = &item.kind
                && item.def.is_nested()
            {
                map.define_nested(item.def, function.name.as_str());
            }
        }
    }

    /// A closure is a type and a function of its own, which typeck makes: it is named by what it is written
    /// in and the number of its body there.
    fn define_closures(&mut self, krate: CrateId, thir: &thir::Thir) {
        let Some(map) = self.crates.get_mut(krate) else {
            return;
        };
        for (def, item) in thir.items() {
            if let thir::Item::Closure(closure) = item {
                let number = def.body_number().unwrap_or(0);
                let name = match closure.forwards {
                    // counted down from the end
                    Some(_) => format!("function{}", u32::MAX - number),
                    None => format!("closure{number}"),
                };
                map.define_nested(def, &name);
            }
        }
    }

    /// `Drop` of `std`.
    pub(crate) fn drop_trait(&self) -> Option<collect::DefId> {
        self.lang.get(Lang::Drop)
    }

    /// What of `std` monomorphization has to know.
    pub(crate) fn standard_items(&self) -> mono::Standard {
        mono::Standard {
            pointers: self.pointer_types(),
            drop_trait: self.drop_trait(),
            boxed_array: self.boxed_array_struct(),
            drop_slice: self.lang.get(Lang::DropSlice),
            free_box: self.lang.get(Lang::FreeBox),
            partial_eq: self.lang.get(Lang::PartialEq),
            hash: self.lang.get(Lang::Hash),
            partial_ord: self.lang.get(Lang::PartialOrd),
            debug: self.lang.get(Lang::Debug),
            write_text: self.lang.get(Lang::WriteText),
            copy_value: self.lang.get(Lang::CopyValue),
            copy_items: self.lang.get(Lang::CopyItems),
            copy_str: self.lang.get(Lang::CopyStr),
            reference_traits: [Lang::Display, Lang::Debug, Lang::Hash]
                .into_iter()
                .filter_map(|lang| self.lang.get(lang))
                .collect(),
        }
    }

    /// `BoxedArray` of `std`, which holds what a `[]T` does.
    pub(crate) fn boxed_array_struct(&self) -> Option<collect::DefId> {
        self.lang.get(Lang::BoxedArray)
    }

    /// `Ptr` and `PtrMut` of `std`: the types that are addresses.
    pub(crate) fn pointer_types(&self) -> Vec<collect::DefId> {
        [Lang::Ptr, Lang::PtrMut]
            .into_iter()
            .filter_map(|lang| self.lang.get(lang))
            .collect()
    }

    /// Types a lowered crate. `std` and the crate itself are all it can see so far.
    /// Types the items of `krate`, or with `instances` adds instances of its templates to a THIR of it.
    fn type_check(
        &mut self,
        krate: CrateId,
        hir: &hir::Hir,
        attached: &Attached,
        instances: Option<(thir::Thir, &[Wanted])>,
    ) -> thir::Thir {
        let lang = |kind| self.lang.get(kind);
        let format = (|| {
            Some(FormatItems {
                start: lang(Lang::FormatStart)?,
                text: lang(Lang::FormatText)?,
                display: lang(Lang::FormatDisplay)?,
                debug: lang(Lang::FormatDebug)?,
                display_spec: lang(Lang::FormatDisplaySpec)?,
                debug_spec: lang(Lang::FormatDebugSpec)?,
                done: lang(Lang::FormatDone)?,
            })
        })();
        let slice = (|| {
            Some(SliceItems {
                index: lang(Lang::SliceIndex)?,
                index_mut: lang(Lang::SliceIndexMut)?,
                range: lang(Lang::SliceRange)?,
                range_mut: lang(Lang::SliceRangeMut)?,
                str_range: lang(Lang::StrRange)?,
                iter: lang(Lang::SliceIter)?,
                iter_mut: lang(Lang::SliceIterMut)?,
            })
        })();
        let standard = self.crates.by_name(standard::STANDARD_NAME);
        let standard = standard.map(DefMap::krate);
        let standard_data = standard.and_then(|standard| self.data.get(standard));

        let program = Program {
            crates: &self.crates,
            attached: standard_data
                .map(CrateData::attached)
                .into_iter()
                .chain([attached])
                .collect(),
        };
        let language = LanguageItems {
            str: lang(Lang::Str),
            range: lang(Lang::Range),
            range_inclusive: lang(Lang::RangeInclusive),
            range_full: lang(Lang::RangeFull),
            iterator: lang(Lang::Iterator),
            into_iterator: lang(Lang::IntoIterator),
            enumerate: lang(Lang::Enumerate),
            map: lang(Lang::Map),
            sorted_map: lang(Lang::SortedMap),
            gather: lang(Lang::Gather),
            gather_each: lang(Lang::GatherEach),
            gather_counted: lang(Lang::GatherCounted),
            join_texts: lang(Lang::JoinTexts),
            join_refs: lang(Lang::JoinRefs),
            join_ref_refs: lang(Lang::JoinRefRefs),
            sum_values: lang(Lang::SumValues),
            sum_refs: lang(Lang::SumRefs),
            slice,
            ptr: lang(Lang::Ptr),
            ptr_mut: lang(Lang::PtrMut),
            size_of: lang(Lang::SizeOf),
            dyn_array: lang(Lang::DynArray),
            cell: lang(Lang::Cell),
            process: lang(Lang::Process),
            deref: lang(Lang::Deref),
            deref_mut: lang(Lang::DerefMut),
            boxed_array: lang(Lang::BoxedArray),
            option: lang(Lang::Option),
            result: lang(Lang::Result),
            sized: lang(Lang::Sized),
            main: self.main_of(krate),
            auto_clone: lang(Lang::AutoClone),
            clone: lang(Lang::Clone),
            debug: lang(Lang::Debug),
            drop: lang(Lang::Drop),
            forget: lang(Lang::Forget),
            copy_str: lang(Lang::CopyStr),
            copy_value: lang(Lang::CopyValue),
            display: lang(Lang::Display),
            partial_eq: lang(Lang::PartialEq),
            hash: lang(Lang::Hash),
            const_panic: lang(Lang::ConstPanic),
            format,
            c_types: self.lang.c_types().collect(),
        };
        let hir_of = |asked| {
            if asked == krate {
                Some(hir)
            } else {
                self.data.get(asked).map(CrateData::hir)
            }
        };
        let typeck::Typed {
            thir,
            faults,
            impls_visited,
        } = match instances {
            None => {
                typeck::check_crate(krate, self.target, language, program, hir_of, &self.values)
            }
            Some((thir, wanted)) => typeck::check_instances(
                thir,
                self.target,
                language,
                program,
                hir_of,
                &self.values,
                wanted,
            ),
        };
        self.counter.impls_visited(impls_visited);
        self.faults
            .extend(faults.into_iter().map(CompileFault::from));
        thir
    }

    /// The `main` of the root package (GRAMMAR 5.19). A binary, with its `src/main` file, has one that is
    /// `pub`, without parameters, and returns nothing or `Res<none, E>` with an `E` that shows; a library has no
    /// `pub main`. A result that typeck could not type passes.
    fn check_main(
        &mut self,
        krate: CrateId,
        thir: &thir::Thir,
        parsed: &ParsedCrate,
        readable: bool,
    ) {
        let Some(map) = self.crates.get(krate) else {
            return;
        };
        let definition = map
            .root_package()
            .and_then(|root| map.named(root, Namespace::Value, "main").first())
            .and_then(|main| Some((*main, map.definition(*main)?)));
        let (kind, span) = match (parsed.root_file("main"), definition) {
            (Some(file), None) if readable => (DriverFaultKind::MissingMain, file),
            (Some(_), Some((main, definition))) => {
                let kind = if definition.visibility() != Visibility::Pub {
                    DriverFaultKind::MissingMain
                } else if is_entry_point(thir, main, self.lang.get(Lang::System)) {
                    return;
                } else {
                    DriverFaultKind::BadMainSignature
                };
                (kind, definition.span())
            }
            (None, Some((_, definition))) if definition.visibility() == Visibility::Pub => {
                (DriverFaultKind::MainInLibrary, definition.span())
            }
            _ => return,
        };
        let fault = DriverFault::new_error(kind, span);
        self.faults.push(fault.into());
    }

    /// Lays out the types of a crate for the target.
    fn lay_out(&mut self, thir: &thir::Thir, mir: &mir::Mir) -> layout::CrateLayouts {
        let (layouts, faults) = layout::lay_out_crate(thir, mir, &self.crates, self.target);
        self.faults
            .extend(faults.into_iter().map(CompileFault::from));
        layouts
    }

    /// Registers a collected crate and checks it: its imports and where its members attach.
    fn check_crate(&mut self, def_map: DefMap) -> Result<Attached, CompileFault> {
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

        // `std` attached its members when it was compiled: the crates after it reuse that
        let standard = self
            .crates
            .by_name(standard::STANDARD_NAME)
            .and_then(|standard| self.data.get(standard.krate()))
            .map(CrateData::attached);
        Ok(resolver.attach_members_with(krate, standard, &mut self.faults))
    }
}

#[cfg(test)]
impl Compiler {
    /// A new crate with the files of `crate_folder` parsed into it and nothing more, to look at one stage.
    fn parse_only(&mut self, crate_folder: &Path, file_system: &impl FileSystem) -> ParsedCrate {
        let krate = self.ast_context.add_crate(Crate::new);
        self.parse_crate(krate, crate_folder, file_system)
    }
}

/// Whether `def` is a function that takes nothing or the `System`, and returns nothing or a `Res` that typeck
/// found fine.
fn is_entry_point(thir: &thir::Thir, def: collect::DefId, system: Option<collect::DefId>) -> bool {
    let Some(thir::Item::Function(signature)) = thir.item(def) else {
        return false;
    };
    let nothing = thir::Type::Primitive(InternalType::None);
    signature.generics.is_empty()
        && match &*signature.parameters {
            [] => true,
            [only] => matches!(
                thir.types().get(only.r#type),
                thir::Type::Named { def, .. } if Some(*def) == system
            ),
            _ => false,
        }
        && (thir.main_error().is_some()
            || signature.return_type == thir::TypeId::ERROR
            || *thir.types().get(signature.return_type) == nothing)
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
        layer: discover::layer_of(&file.path, &file.package),
    });
    let (def, collect_faults) = collect_crate(krate, crate_name, units);
    faults.extend(collect_faults.into_iter().map(CompileFault::from));
    def
}

/// Whether `inner` is a place in `outer`.
fn is_within(inner: &Span, outer: Span) -> bool {
    let at = |place: utils::span::SpanLine| (place.line, place.offset);
    inner.path == outer.path && at(outer.start) <= at(inner.start) && at(inner.end) <= at(outer.end)
}
