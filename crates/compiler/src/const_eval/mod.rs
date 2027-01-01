//! Every constant of a crate is worked out at compile time, by running it on the interpreter (GRAMMAR 5.13
//! and 5.29). What ends the run is a fault; a number or a text that comes out takes the place of the body that
//! made it.

mod fault;

use std::collections::{HashMap, HashSet};

use ::resolve::Attached;
use ast::{ArrayKind, AttributeTokenKind, CrateId};
use collect::DefId;
use faults::{FaultMode, Faultable};
use hir::{FunctionKind, ItemKind};
use interpreter::{ConstError, ConstLimits, RunError, Value};
use lowering::{LowerFault, LowerFaultKind};
use mir::{
    AssertKind, Constant, ConstantKind, FunctionRef, Operand, Place, Rvalue, Statement,
    StatementKind, Terminator, TerminatorKind,
};
use thir::{ConstKey, ConstValue};
use thir::{Item, Thir, Type, TypeId};
use utils::{collections::shared_str::SharedStrFactory, span::Span};
use vocab::{InternalType, Literal, LiteralString, NumberValue, SuffixedNumber};

pub use fault::{ConstFault, ConstFaultKind, ConstFaultTag};

use crate::{CompileFault, Compiler, CrateData, ParsedCrate};

/// The steps a constant may take when its file says nothing (GRAMMAR 5.29).
const FUEL: u64 = 10_000_000;
/// The calls that may be nested in a constant.
const DEPTH: usize = 256;

/// What is being worked out: a constant, or the length of an array type.
struct Evaluated {
    /// the constant, or what the length is written in
    def: DefId,
    name: Box<str>,
    /// the value as it is written
    value: Span,
    r#type: TypeId,
    fuel: u64,
}

impl Compiler {
    /// Types `krate`. What it asks to have worked out, the length of an array type or what a `const`
    /// statement goes by, needs the crate typed: it is typed again with the values, until nothing is left.
    pub(crate) fn type_check_and_expand(
        &mut self,
        krate: CrateId,
        parsed: &ParsedCrate,
        hir: &hir::Hir,
        attached: &Attached,
    ) -> Thir {
        let mut said = Vec::new();
        loop {
            let before = self.faults.len();
            let thir = self.type_check(krate, hir, attached, None);
            let pending: Vec<_> = thir
                .queries()
                .map(|(key, _)| key.clone())
                .filter(|key| !self.values.contains_key(key))
                .collect();
            if pending.is_empty() {
                self.faults.append(&mut said);
                return thir;
            }
            let of_pass = self.faults.split_off(before);
            let worked_out = self.evaluate_queries(&thir, parsed, hir, &mut said);
            if worked_out > 0 {
                continue;
            }
            // none can be: each needs itself, unless a fault of the crate is in the way
            let faulty = of_pass.iter().any(|fault| fault.mode() == FaultMode::Error);
            if !faulty
                && said.is_empty()
                && let Some(span) = pending.first().and_then(|key| span_of(hir, key))
            {
                let chain = "a compile-time value is needed to work it out".into();
                let kind = ConstFaultKind::ConstCycle { chain };
                said.push(ConstFault::new_error(kind, span).into());
            }
            self.values
                .extend(pending.into_iter().map(|key| (key, None)));
        }
    }

    /// Adds the instances `wanted` of templates of `krate` to `thir`, each fault with where the instance is
    /// used. What they ask to have worked out is, as for the crate itself.
    pub(crate) fn type_check_instances(
        &mut self,
        krate: CrateId,
        data: &CrateData,
        base: Thir,
        wanted: &[(&mono::Missing, Box<[TypeId]>)],
    ) -> Thir {
        let mut said = Vec::new();
        loop {
            let before = self.faults.len();
            let asked = base.queries().count();
            let mut thir = base.clone();
            for (missing, generics) in wanted {
                let from = self.faults.len();
                let one = [(missing.function, generics.clone())];
                thir = self.type_check(krate, &data.hir, &data.attached, Some((thir, &one)));
                let note = format!("`{}` is used here", missing.name);
                for fault in &mut self.faults[from..] {
                    fault.used_at(missing.span, &note);
                }
            }
            let pending: Vec<_> = thir
                .queries()
                .skip(asked)
                .map(|(key, _)| key.clone())
                .filter(|key| !self.values.contains_key(key))
                .collect();
            if pending.is_empty() {
                self.faults.append(&mut said);
                // every copy of a template has the mistakes of what is written
                let mut seen = HashSet::new();
                let new = self.faults.split_off(before);
                self.faults.extend(new.into_iter().filter(|fault| {
                    seen.insert(format!("{:?} {}", fault.span(), fault.message()))
                }));
                return thir;
            }
            let of_pass = self.faults.split_off(before);
            if self.evaluate_queries(&thir, &data.parsed, &data.hir, &mut said) == 0 {
                // the crate was typed without these: none can be worked out
                let faulty = of_pass.iter().any(|fault| fault.mode() == FaultMode::Error);
                if !faulty
                    && said.is_empty()
                    && let Some(span) = pending.first().and_then(|key| span_of(&data.hir, key))
                {
                    let chain = "a compile-time value is needed to work it out".into();
                    let kind = ConstFaultKind::ConstCycle { chain };
                    said.push(ConstFault::new_error(kind, span).into());
                }
                self.values
                    .extend(pending.into_iter().map(|key| (key, None)));
            }
        }
    }

    /// Works out what `thir` asks for that is not known and can be. Gives how many that was. One that fails
    /// in a pass where others were worked out is tried again, since it may need one of those; what fails in a
    /// pass where none was is said, and has no number.
    fn evaluate_queries(
        &mut self,
        thir: &Thir,
        parsed: &ParsedCrate,
        hir: &hir::Hir,
        faults: &mut Vec<CompileFault>,
    ) -> usize {
        let (mut mir, _) = builder::lower_crate(thir);
        let mut entries = Vec::new();
        for (position, (key, source)) in thir.queries().enumerate() {
            if self.values.contains_key(key) {
                continue;
            }
            let Some(body) = builder::lower_query(thir, &mut mir, source) else {
                continue;
            };
            // bodies of its own, at positions no default value has
            let position = usize::MAX - position;
            mir.insert_default(key.body.owner(), position, body);
            entries.push((key.clone(), position));
        }
        borrowck::elaborate_drops(&mut mir);

        let mut constants = self.constants();
        constants.extend(constants_in(thir, hir));
        let mut worked_out = 0;
        let mut failed = Vec::new();
        for (key, position) in entries {
            let Some(span) = span_of(hir, &key) else {
                continue;
            };
            let owner = key.body.owner();
            let evaluated = Evaluated {
                def: owner,
                name: self.definition_name(owner),
                value: span,
                r#type: TypeId::ERROR,
                fuel: fuel_of(parsed, span),
            };
            let entry = FunctionRef {
                function: owner,
                generics: Default::default(),
                default: Some(position),
                callee: Default::default(),
            };
            let current = mono::Source { mir: &mir, thir };
            match self.evaluate(Some(current), entry, &evaluated, &constants) {
                Ok(Some(value)) => {
                    self.values.insert(key, Some(const_value(value)));
                    worked_out += 1;
                }
                Ok(None) => (),
                Err(Stopped::Fault(fault)) => failed.push((key, Some(fault))),
                // a function it calls has no body yet: it may have one the next time
                Err(Stopped::Run(error, _)) if matches!(error.error, RunError::NoBody(_)) => {}
                // only constants can be in a circle, which is said for them
                Err(Stopped::Run(error, _)) if error.error == RunError::ConstCycle => {
                    failed.push((key, None));
                }
                Err(Stopped::Run(error, message)) => {
                    let uses = HashMap::new();
                    let fault = self.failed(&evaluated, &constants, &uses, error, message);
                    // without a fault when another constant or an earlier fault says it
                    failed.push((key, fault.map(|(fault, _)| fault)));
                }
            }
        }
        if worked_out > 0 {
            return worked_out;
        }
        let settled = failed.len();
        for (key, fault) in failed {
            self.values.insert(key, None);
            faults.extend(fault);
        }
        settled
    }

    /// The constants of the compiled crates.
    fn constants(&self) -> HashSet<DefId> {
        self.data
            .values()
            .flat_map(|data| constants_in(&data.thir, &data.hir))
            .collect()
    }
    /// Works out the constants of `krate`, which has its data, and says what went wrong.
    pub(crate) fn evaluate_constants(&mut self, krate: CrateId) -> Vec<CompileFault> {
        let constants = self.constants();
        let uses = self.uses_of(krate, &constants);
        let mut faults = Vec::new();
        let mut in_a_cycle = HashSet::new();
        for evaluated in self.constants_of(krate) {
            if in_a_cycle.contains(&evaluated.def) {
                continue;
            }
            let entry = FunctionRef::plain(evaluated.def);
            match self.evaluate(None, entry, &evaluated, &constants) {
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

    /// `ZeroLimit` for the loops of `krate` whose limit is a constant that was worked out to zero.
    pub(crate) fn zero_limits(&self, krate: CrateId) -> Vec<CompileFault> {
        let Some(data) = self.data.get(krate) else {
            return Vec::new();
        };
        data.thir
            .limits()
            .iter()
            .filter(|(constant, _)| {
                let defined = self.data.get(constant.krate());
                defined
                    .and_then(|data| data.mir.body(*constant))
                    .is_some_and(gives_zero)
            })
            .map(|(_, span)| LowerFault::new_warning(LowerFaultKind::ZeroLimit, *span).into())
            .collect()
    }

    /// The constants of `krate` that have a body to run.
    fn constants_of(&self, krate: CrateId) -> Vec<Evaluated> {
        let Some(data) = self.data.get(krate) else {
            return Vec::new();
        };
        constants_in(&data.thir, &data.hir)
            .filter_map(|def| {
                let r#type = match data.thir.item(def)? {
                    Item::Global(r#type) => *r#type,
                    Item::Function(signature) => signature.return_type,
                    _ => return None,
                };
                let body = data.mir.body(def)?;
                let item = data.hir.item(def)?.span;
                Some(Evaluated {
                    def,
                    name: self.definition_name(def),
                    value: body.local(body.return_local()).span,
                    r#type,
                    fuel: fuel_of(&data.parsed, item),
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

    /// Runs `entry`, which is in a compiled crate or in `current`.
    fn evaluate(
        &self,
        current: Option<mono::Source<'_>>,
        entry: FunctionRef,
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
            .chain(current)
            .collect();
        let program =
            mono::monomorphize(&sources, &self.crates, entry, None, self.standard_items())
                .map_err(|fault| Stopped::Fault(fault.into()))?;
        self.counter.instances(program.instantiated());
        self.counter.drop_lookups(program.drop_lookups());
        let (layouts, faults) =
            layout::lay_out_types(&program, program.types(), &self.crates, self.target);
        // a type without a layout is reported where the crate is laid out
        if !faults.is_empty() {
            return Ok(None);
        }
        let program = interpreter::Program {
            test_backends: false,
            program: &program,
            layouts: &layouts,
            target: self.target,
            step_limit: evaluated.fuel,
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
        let name = evaluated.name.clone();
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
                limit: evaluated.fuel,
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

/// The constants of `thir`: those of a package, and those of a type whose value does not depend on a type
/// parameter. One that does is worked out where it is used.
fn constants_in<'a>(thir: &'a Thir, hir: &'a hir::Hir) -> impl Iterator<Item = DefId> + 'a {
    thir.items()
        .filter(|(def, item)| match item {
            Item::Global(_) => true,
            Item::Function(signature) => {
                signature.generics.is_empty() && is_associated_constant(hir, *def)
            }
            _ => false,
        })
        .map(|(def, _)| def)
}

fn is_associated_constant(hir: &hir::Hir, def: DefId) -> bool {
    matches!(
        hir.item(def).map(|item| &item.kind),
        Some(ItemKind::Function(function))
            if function.constant || matches!(function.kind, FunctionKind::Constant)
    )
}

/// The literal zero that `body` gives, when that is all it does.
fn gives_zero(body: &mir::Body) -> bool {
    let Some((_, entry)) = body.blocks().next() else {
        return false;
    };
    let value = match entry.statements.first().map(|statement| &statement.kind) {
        Some(StatementKind::Assign {
            value: Rvalue::Use(Operand::Constant(constant)),
            ..
        }) => &constant.kind,
        _ => return false,
    };
    let ConstantKind::Literal(literal) = value else {
        return false;
    };
    match literal {
        Literal::Int(value) => *value == 0,
        Literal::Uint(value) => *value == 0,
        Literal::Suffixed(number) => {
            matches!(number.value, NumberValue::Int(0) | NumberValue::Uint(0))
        }
        _ => false,
    }
}

/// Where the expression of `key` is written.
fn span_of(hir: &hir::Hir, key: &ConstKey) -> Option<Span> {
    Some(hir.body(key.body)?.expression(key.expression).span)
}

fn const_value(value: Value) -> ConstValue {
    match value {
        Value::None => ConstValue::None,
        Value::Bool(value) => ConstValue::Bool(value),
        Value::Char(value) => ConstValue::Char(value),
        Value::Int(value) => ConstValue::Int(value),
        Value::Uint(value) => ConstValue::Uint(value),
        Value::Float(value) => ConstValue::Float(value.to_bits()),
        Value::Str(text) => ConstValue::Str(text),
    }
}

/// `#![constFuel(n)]` of the file that `span` is in, or the default.
fn fuel_of(parsed: &ParsedCrate, span: Span) -> u64 {
    parsed
        .files
        .iter()
        .filter(|file| file.id == span.path)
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
