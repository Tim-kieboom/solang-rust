//! The `#[test]` functions of a crate and running one of them in the interpreter.

use std::io::Write;

use ast::CrateId;
use collect::DefId;
use interpreter::{Leftover, RunError};
use utils::span::Span;

use crate::{Compiler, CrateData, lang::Lang};

/// A function marked `#[test]`.
#[derive(Debug)]
pub struct Test {
    pub(crate) def: DefId,
    pub name: String,
    /// `#[shouldPanic]`
    pub expects_panic: bool,
    /// it takes something the harness does not have: only an `Fs` and a `System` can be handed out so far
    pub unsupported: bool,
}

/// How a run of a test ended.
#[derive(Debug)]
pub struct TestRun {
    pub ran: Result<Leftover, RunError>,
    /// for a panic: the call or check outside `std` that it came from
    pub panicked_at: Option<Span>,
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
            [Lang::Env, Lang::Fs, Lang::System]
                .into_iter()
                .any(|it| self.lang.get(it) == Some(*def))
        })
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
        let program = interpreter::Program {
            program: &concrete.program,
            layouts: &concrete.layouts,
            target: self.target,
            step_limit: self.step_limit,
            test_backends: true,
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
            ran: ran.map(|finished| finished.leftover),
            panicked_at,
        })
    }
}
