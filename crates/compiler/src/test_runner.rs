//! The `#[test]` functions of a crate and running one of them in the interpreter.

use std::io::Write;

use ast::CrateId;
use collect::DefId;
use interpreter::{Leftover, RunError};
use utils::span::Span;

use crate::{Compiler, Concrete, CrateData, lang::Lang};

/// A function marked `#[test]`.
#[derive(Debug)]
pub struct Test {
    pub(crate) def: DefId,
    pub name: String,
    /// `#[shouldPanic]`
    pub expects_panic: bool,
    /// it takes something the harness does not have: only the capabilities that are built and a `System` can be handed out so far
    pub unsupported: bool,
}

/// How a run of a test ended.
#[derive(Debug)]
pub struct TestRun {
    pub ran: Result<Leftover, RunError>,
    /// for a panic: the call or check outside `std` that it came from
    pub panicked_at: Option<Span>,
    /// the functions the test calls that have no code, see [`Compiler::faults_behind_test`]
    pub(crate) bodiless: Vec<DefId>,
}

impl Compiler {
    /// The tests of `krate`, which was compiled in [`Mode::Test`](crate::Mode), in the order they are written.
    pub fn tests(&self, krate: CrateId) -> Vec<Test> {
        let Some(data) = self.data.get(krate) else {
            return Vec::new();
        };
        let marked = |item: &hir::Item, name: &str| {
            item.attributes
                .iter()
                .any(|attribute| &*attribute.name == name)
        };
        let mut tests: Vec<_> = data
            .hir()
            .items()
            .filter(|item| marked(item, "test"))
            .filter_map(|item| {
                let hir::ItemKind::Function(function) = &item.kind else {
                    return None;
                };
                Some(Test {
                    def: item.def,
                    name: function.name.as_str().to_string(),
                    expects_panic: marked(item, "shouldPanic"),
                    unsupported: !self.can_be_handed_to(data, item.def),
                })
            })
            .collect();
        tests.sort_by_key(|test| test.def);
        tests
    }

    /// Whether each parameter of the test `def` is something the harness hands out.
    fn can_be_handed_to(&self, data: &CrateData, def: DefId) -> bool {
        let thir = data.thir();
        let Some(thir::Item::Function(signature)) = thir.item(def) else {
            return false;
        };
        signature.parameters.iter().all(|parameter| {
            let thir::Type::Named { def, .. } = thir.types().get(parameter.r#type) else {
                return false;
            };
            [Lang::Env, Lang::Fs, Lang::Process, Lang::System]
                .into_iter()
                .any(|it| self.lang.get(it) == Some(*def))
        })
    }

    /// The backends of what the test `def` is handed: those of a test, and the real ones it asks for.
    fn backends(&self, krate: CrateId, def: DefId, concrete: &Concrete) -> Option<Vec<Vec<u64>>> {
        let data = self.data.get(krate)?;
        let item = data.hir().items().find(|item| item.def == def)?;
        let number = |capability: DefId| {
            let real = [
                (Lang::Env, "env"),
                (Lang::Fs, "fs"),
                (Lang::Process, "process"),
            ]
            .into_iter()
            .any(|(lang, kind)| {
                self.lang.get(lang) == Some(capability) && item.asks_for_real(kind)
            });
            u64::from(!real)
        };
        let thir::Item::Function(signature) = data.thir().item(def)? else {
            return None;
        };
        let body = concrete.program.body(concrete.program.entry())?;
        let parameters = signature.parameters.iter().zip(body.parameters());
        parameters
            .map(|(parameter, &local)| {
                let thir::Type::Named { def, .. } = data.thir().types().get(parameter.r#type)
                else {
                    return None;
                };
                if self.lang.get(Lang::System) != Some(*def) {
                    return Some(vec![number(*def)]);
                }
                let layout = concrete.layouts.of(body.local(local).r#type)?;
                self.system_backends(*def, layout, number)
            })
            .collect()
    }

    /// The backends of the fields of a `System`, each a word, in the order they are in memory.
    fn system_backends(
        &self,
        system: DefId,
        layout: &layout::Layout,
        number: impl Fn(DefId) -> u64,
    ) -> Option<Vec<u64>> {
        let thir = self.data.get(system.krate())?.thir();
        let thir::Item::Struct(declared) = thir.item(system)? else {
            return None;
        };
        let mut numbers = vec![0; declared.fields.len()];
        let width = layout.size / numbers.len().max(1) as u64;
        for (field, &offset) in declared.fields.iter().zip(layout.offsets.iter()) {
            let thir::Type::Named { def, .. } = thir.types().get(field.r#type) else {
                return None;
            };
            *numbers.get_mut(offset.checked_div(width)? as usize)? = number(*def);
        }
        Some(numbers)
    }

    /// Runs `test`, a test of `krate`. `None` when it cannot be run, which [`Compiler::faults`] says.
    pub fn run_test(
        &mut self,
        krate: CrateId,
        test: &Test,
        output: &mut dyn Write,
        errors: &mut dyn Write,
    ) -> Option<TestRun> {
        let concrete = self.monomorphize(krate, test.def)?;
        let backends = self.backends(krate, test.def, &concrete)?;
        let program = interpreter::Program {
            program: &concrete.program,
            layouts: &concrete.layouts,
            target: self.target,
            step_limit: self.step_limit,
            backends: &backends,
        };
        let (ran, trace) = interpreter::run_traced(program, output, errors);
        // what panics inside `std` was asked for by the code that calls it
        let sources = self.ast_context.sources();
        let panicked_at = trace.into_iter().find(|span| {
            sources
                .get(span.path)
                .is_ok_and(|path| !path.starts_with(crate::standard::STANDARD_FOLDER))
        });
        Some(TestRun {
            bodiless: concrete.program.bodiless().to_vec(),
            ran: ran.map(|finished| finished.leftover),
            panicked_at,
        })
    }
}
