//! Every constant of a crate is worked out at compile time, by running it on the interpreter (GRAMMAR 5.13
//! and 5.29). What ends the run is a fault; a number or a text that comes out takes the place of the body that
//! made it.

mod fault;

use std::collections::{HashMap, HashSet};

use ast::{ArrayKind, AttributeTokenKind, CrateId};
use collect::DefId;
use faults::Faultable;
use interpreter::{ConstError, ConstLimits, RunError, Value};
use mir::{
    AssertKind, Constant, ConstantKind, Operand, Place, Rvalue, Statement, StatementKind,
    Terminator, TerminatorKind,
};
use thir::{Item, Type, TypeId};
use utils::{collections::shared_str::SharedStrFactory, span::Span};
use vocab::{InternalType, Literal, LiteralString, NumberValue, SuffixedNumber};

pub use fault::{ConstFault, ConstFaultKind, ConstFaultTag};

use crate::{CompileFault, Compiler};

/// The steps a constant may take when its file says nothing (GRAMMAR 5.29).
const FUEL: u64 = 10_000_000;
/// The calls that may be nested in a constant.
const DEPTH: usize = 256;

/// The constant that is being worked out.
struct Evaluated {
    def: DefId,
    /// the whole declaration
    item: Span,
    /// the value as it is written
    value: Span,
    r#type: TypeId,
}

impl Compiler {
    /// Works out the constants of `krate`, which has its data, and says what went wrong.
    pub(crate) fn evaluate_constants(&mut self, krate: CrateId) -> Vec<CompileFault> {
        let constants: HashSet<DefId> = self
            .data
            .values()
            .flat_map(|data| data.thir.items())
            .filter(|(_, item)| matches!(item, Item::Global(_)))
            .map(|(def, _)| def)
            .collect();
        let uses = self.uses_of(krate, &constants);
        let mut faults = Vec::new();
        let mut in_a_cycle = HashSet::new();
        for evaluated in self.constants_of(krate) {
            if in_a_cycle.contains(&evaluated.def) {
                continue;
            }
            match self.evaluate(&evaluated, &constants) {
                Ok(None) => (),
                Ok(Some(value)) => self.fold(krate, &evaluated, value),
                Err(Stopped::Fault(fault)) => faults.push(fault),
                Err(Stopped::Run(error, message)) => {
                    let fault = self.failed(&evaluated, &constants, &uses, error, message);
                    if let Some((fault, cycle)) = fault {
                        in_a_cycle.extend(cycle);
                        faults.push(fault);
                    }
                }
            }
        }
        faults
    }

    /// The constants of `krate` that have a body to run.
    fn constants_of(&self, krate: CrateId) -> Vec<Evaluated> {
        let Some(data) = self.data.get(krate) else {
            return Vec::new();
        };
        data.thir
            .items()
            .filter_map(|(def, item)| {
                let &Item::Global(r#type) = item else {
                    return None;
                };
                let body = data.mir.body(def)?;
                Some(Evaluated {
                    def,
                    item: data.hir.item(def)?.span,
                    value: body.local(body.return_local()).span,
                    r#type,
                })
            })
            .collect()
    }

    /// Where each constant is first read in `krate`.
    fn uses_of(&self, krate: CrateId, constants: &HashSet<DefId>) -> HashMap<DefId, Span> {
        let mut uses = HashMap::new();
        let Some(data) = self.data.get(krate) else {
            return uses;
        };
        let bodies = data.mir.bodies().map(|(_, body)| body);
        for body in bodies.chain(data.mir.default_values()) {
            for (_, block) in body.blocks() {
                if let Some(Terminator {
                    kind: TerminatorKind::Call { function, .. },
                    span,
                }) = &block.terminator
                    && constants.contains(&function.function)
                {
                    uses.entry(function.function).or_insert(*span);
                }
            }
        }
        uses
    }

    fn evaluate(
        &self,
        evaluated: &Evaluated,
        constants: &HashSet<DefId>,
    ) -> Result<Option<Value>, Stopped> {
        let sources: Vec<_> = self
            .data
            .values()
            .map(|data| mono::Source {
                mir: &data.mir,
                thir: &data.thir,
            })
            .collect();
        let program = mono::monomorphize(
            &sources,
            &self.crates,
            evaluated.def,
            None,
            self.pointer_types(),
            self.drop_trait(),
        )
        .map_err(|fault| Stopped::Fault(fault.into()))?;
        let (layouts, faults) =
            layout::lay_out_types(&program, program.types(), &self.crates, self.target);
        // a type without a layout is reported where the crate is laid out
        if !faults.is_empty() {
            return Ok(None);
        }
        let program = interpreter::Program {
            program: &program,
            layouts: &layouts,
            target: self.target,
            step_limit: self.fuel_of(evaluated),
        };
        let limits = ConstLimits {
            constants,
            depth: DEPTH,
        };
        let mut errors = Vec::new();
        match interpreter::evaluate(program, limits, &mut errors) {
            Ok(value) => Ok(Some(value)),
            Err(error) => {
                let message = String::from_utf8_lossy(&errors).trim().into();
                Err(Stopped::Run(error, message))
            }
        }
    }

    /// `#![constFuel(n)]` of the file that declares the constant, or the default.
    fn fuel_of(&self, evaluated: &Evaluated) -> u64 {
        let files = self
            .data
            .get(evaluated.def.krate())
            .into_iter()
            .flat_map(|data| &data.parsed.files);
        files
            .filter(|file| file.id == evaluated.item.path)
            .flat_map(|file| file.file.attributes.iter())
            .filter(|attribute| &*attribute.name == "constFuel")
            .filter_map(|attribute| attribute.arguments.as_ref())
            .find_map(|arguments| match &arguments.first()?.kind {
                AttributeTokenKind::Literal(Literal::Int(fuel)) => u64::try_from(*fuel).ok(),
                AttributeTokenKind::Literal(Literal::Uint(fuel)) => u64::try_from(*fuel).ok(),
                _ => None,
            })
            .unwrap_or(FUEL)
    }

    /// The fault of a run that did not end with a value, and the constants of the circle when it is one.
    /// `None` when another constant or an earlier fault says it.
    fn failed(
        &self,
        evaluated: &Evaluated,
        constants: &HashSet<DefId>,
        uses: &HashMap<DefId, Span>,
        error: ConstError,
        message: Box<str>,
    ) -> Option<(CompileFault, Vec<DefId>)> {
        let ConstError { error, calls } = error;
        let name = self.definition_name(evaluated.def);
        let chain = || self.chain(&calls);
        // what goes wrong inside another constant is that one's to say
        let innermost = calls.iter().rev().find(|def| constants.contains(def));
        if error != RunError::ConstCycle && innermost.is_some_and(|def| *def != evaluated.def) {
            return None;
        }
        let kind = match error {
            RunError::ConstCycle => ConstFaultKind::ConstCycle { chain: chain() },
            RunError::StepLimit => ConstFaultKind::ConstFuelExhausted {
                name,
                limit: self.fuel_of(evaluated),
                chain: chain(),
            },
            RunError::StackOverflow => ConstFaultKind::ConstDepth { name, limit: DEPTH },
            RunError::Panic(AssertKind::Overflow | AssertKind::ShiftOverflow) => {
                ConstFaultKind::ConstOverflow { name }
            }
            RunError::Panic(AssertKind::DivideByZero) => ConstFaultKind::ConstDivideByZero { name },
            RunError::Panicked => ConstFaultKind::ConstPanic { name, message },
            // a function with a fault of its own has no body
            RunError::NoBody(_) if self.error_count() > 0 => return None,
            _ => {
                let kind = builder::BuildFaultKind::NotYetSupported {
                    what: "working out this constant".into(),
                };
                let fault = builder::BuildFault::new_error(kind, evaluated.value);
                return Some((fault.into(), Vec::new()));
            }
        };
        let cycle = match error {
            RunError::ConstCycle => calls.clone(),
            _ => Vec::new(),
        };
        // a panic is said where the constant is used (GRAMMAR 5.29), the rest where it is declared
        let panics = matches!(error, RunError::Panic(_) | RunError::Panicked);
        let fault = match uses.get(&evaluated.def) {
            Some(&used) if panics => ConstFault::new_error(kind, used)
                .with_label(evaluated.value, "the value that is worked out here"),
            _ => ConstFault::new_error(kind, evaluated.value),
        };
        Some((fault.into(), cycle))
    }

    fn definition_name(&self, def: DefId) -> Box<str> {
        self.crates
            .get(def.krate())
            .and_then(|map| map.definition(def))
            .map_or_else(|| "?".into(), |definition| (&**definition.name()).into())
    }

    /// The calls by name, the outermost first, the middle of a long one left out.
    fn chain(&self, calls: &[DefId]) -> Box<str> {
        const SHOWN: usize = 4;
        let names: Vec<_> = calls.iter().map(|def| self.definition_name(*def)).collect();
        let text = match names.len() > 2 * SHOWN {
            true => {
                let (first, last) = (&names[..SHOWN], &names[names.len() - SHOWN..]);
                format!("{} -> .. -> {}", first.join(" -> "), last.join(" -> "))
            }
            false => names.join(" -> "),
        };
        text.into()
    }

    /// Puts the value that was worked out in the place of the body of the constant. A value with parts, or of
    /// a `distinct` type, stays worked out by its body.
    fn fold(&mut self, krate: CrateId, evaluated: &Evaluated, value: Value) {
        let Some(data) = self.data.get_mut(krate) else {
            return;
        };
        let Some(literal) = literal_of(data.mir.types(), evaluated.r#type, value) else {
            return;
        };
        let Some(old) = data.mir.body(evaluated.def) else {
            return;
        };
        let span = old.local(old.return_local()).span;
        let mut body = mir::Body::new(evaluated.r#type, span);
        let entry = body.alloc_block();
        let constant = Constant {
            kind: ConstantKind::Literal(literal),
            r#type: evaluated.r#type,
        };
        let assign = StatementKind::Assign {
            place: Place::local(body.return_local()),
            value: Rvalue::Use(Operand::Constant(constant)),
        };
        let block = body.block_mut(entry);
        block.statements.push(Statement {
            kind: assign,
            span,
            written: span,
        });
        block.terminator = Some(Terminator {
            kind: TerminatorKind::Return,
            span,
        });
        data.mir.insert_body(evaluated.def, body);
    }
}

/// Why a constant has no value.
enum Stopped {
    Fault(CompileFault),
    /// the run ended early, with what was written to the error stream
    Run(ConstError, Box<str>),
}

/// The literal that is `value`, for the types that one can be written of.
fn literal_of(types: &thir::TypeTable, r#type: TypeId, value: Value) -> Option<Literal> {
    let suffix = match types.get(r#type) {
        Type::Primitive(primitive) => Some(*primitive),
        _ => None,
    };
    let number = |value| {
        let suffix = suffix?;
        Some(Literal::Suffixed(SuffixedNumber { value, suffix }))
    };
    match value {
        Value::Bool(value) => suffix
            .filter(|it| *it == InternalType::Bool)
            .map(|_| Literal::Bool(value)),
        Value::Char(value) => suffix
            .filter(|it| *it == InternalType::Char)
            .map(|_| Literal::Char(value)),
        Value::Int(value) => number(NumberValue::Int(value)),
        Value::Uint(value) => number(NumberValue::Uint(value)),
        Value::Float(value) => number(NumberValue::Float(value)),
        // a `&str`: the only type whose value the interpreter gives as a text
        Value::Str(text) => {
            let text_type = matches!(types.get(r#type), Type::Reference { inner, .. }
                if !matches!(types.get(*inner), Type::Array { kind: ArrayKind::Dynamic, .. }));
            text_type.then(|| {
                let text = SharedStrFactory::default().get_shared_str(&text);
                Literal::String(LiteralString::new(text))
            })
        }
        Value::None => None,
    }
}
