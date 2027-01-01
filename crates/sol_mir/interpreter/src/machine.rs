//! Runs the blocks of one function after the other. The locals of every call live in one memory, a stack, and
//! the calls are a list of frames, so that deep recursion ends in an error and not in a crash. A value is its
//! bytes, laid out as the target says; only operators and checks read it as a [`Value`].

use std::{collections::HashMap, io::Write};

use ast::ArrayKind;
use collect::DefId;
use layout::Layout;
use mir::{
    BlockId, Body, Constant, ConstantKind, FunctionRef, LocalId, Operand, Place, Projection,
    Rvalue, StatementKind, SwitchCase, TerminatorKind, Unwind,
};
use mono::Foreign;
use thir::{Shape, Shapes, Type, TypeId};
use utils::span::Span;
use vocab::{InternalType, Literal, NumberValue, PointerWidth, StringKind};

use crate::{
    ConstError, ConstLimits, Finished, Program, RunError, Value,
    heap::{HEAP, Heap},
    host, operator,
};

/// The calls that may be open at once.
const MAX_DEPTH: usize = 1 << 16;
/// The bytes the locals of all open calls may take.
const MAX_MEMORY: u64 = 1 << 26;
/// Where the bytes of the literals are: above the stack, and within what a word of 32 bits reaches.
const STATICS: u64 = 1 << 28;
/// The first bytes of the stack are no one's: an access there is through the null pointer.
const NULL_BYTES: u64 = 16;

pub(crate) struct Machine<'a, 'o> {
    program: Program<'a>,
    output: &'o mut dyn Write,
    errors: &'o mut dyn Write,
    memory: Vec<u8>,
    /// the bytes of the string and byte string literals that were read, which no call takes with it
    statics: Statics,
    heap: Heap,
    /// the files a test wrote
    files: host::Files,
    /// where in `statics` each literal is, so that one read in a loop is stored once
    literals: HashMap<Box<[u8]>, u64>,
    frames: Vec<Frame<'a>>,
    /// the panic that the calls are being left for
    panicking: Option<RunError>,
    /// the entry has returned, and its result is being reported
    reporting: bool,
    /// set while a constant is worked out
    limits: Option<ConstLimits<'a>>,
    /// the functions that were being run where a panic started
    panicked_in: Vec<DefId>,
    /// what each open call was at where a panic started, the innermost first
    panicked_at: Vec<Span>,
}

/// One call that is running.
struct Frame<'a> {
    function: DefId,
    body: &'a Body,
    block: BlockId,
    /// where each local starts, in the order of the locals
    locals: Vec<(LocalId, u64)>,
    /// how far the memory was filled before this call
    mark: usize,
    /// what the caller does with the result; `None` for the function that is run
    resume: Option<Resume>,
}

#[derive(Clone, Copy)]
struct Resume {
    destination: Slot,
    /// `None` after a call that never returns
    target: Option<BlockId>,
    /// where the caller goes on when the call panics
    unwind: Unwind,
}

/// A value in memory.
#[derive(Clone, Copy)]
struct Slot {
    address: u64,
    r#type: TypeId,
}

impl<'a, 'o> Machine<'a, 'o> {
    pub(crate) fn new(
        program: Program<'a>,
        output: &'o mut dyn Write,
        errors: &'o mut dyn Write,
    ) -> Self {
        Self {
            program,
            output,
            errors,
            memory: vec![0; NULL_BYTES as usize],
            heap: Heap::default(),
            files: host::Files::default(),
            statics: Statics::default(),
            literals: HashMap::new(),
            frames: Vec::new(),
            panicking: None,
            reporting: false,
            limits: None,
            panicked_in: Vec::new(),
            panicked_at: Vec::new(),
        }
    }

    /// [`Machine::run`], and where the run was when it panicked.
    pub(crate) fn run_traced(mut self) -> (Result<Finished, RunError>, Vec<Span>) {
        let ran = self.finish();
        (ran, self.panicked_at)
    }

    pub(crate) fn run(mut self) -> Result<Finished, RunError> {
        self.finish()
    }

    fn finish(&mut self) -> Result<Finished, RunError> {
        self.check_foreign()?;
        let entry = self.program.program.entry();
        let arguments = self.handed(entry)?;
        self.enter(entry, &arguments, None)?;
        for step in 0..self.program.step_limit {
            if let Some(result) = self.step()? {
                return Ok(Finished {
                    value: result,
                    leftover: self.heap.leftover(),
                    steps: step + 1,
                });
            }
        }
        Err(RunError::StepLimit)
    }

    /// What the entry is handed, when it takes parameters: capabilities, or a `System` of them. Each one is a
    /// word, the number of its backend.
    fn handed(&self, entry: &FunctionRef) -> Result<Vec<Vec<u8>>, RunError> {
        let body = self
            .program
            .program
            .body(entry)
            .ok_or(RunError::NoBody(entry.function))?;
        let word = self.program.target.fixed_width(InternalType::Uint);
        let width = encode(Value::Uint(0), word).len();
        body.parameters()
            .iter()
            .enumerate()
            .map(|(index, &parameter)| {
                let local = body.locals().find(|(id, _)| *id == parameter);
                let (_, local) =
                    local.ok_or(RunError::NotSupported("a parameter without a local"))?;
                let size = self.layout(local.r#type)?.size;
                let numbers = self.program.backends.get(index);
                Ok((0..size as usize / width)
                    .map(|at| numbers.and_then(|it| it.get(at)).copied().unwrap_or(0))
                    .flat_map(|number| encode(Value::Uint(number.into()), word))
                    .collect())
            })
            .collect()
    }

    pub(crate) fn evaluate(mut self, limits: ConstLimits<'a>) -> Result<Value, ConstError> {
        self.limits = Some(limits);
        self.run_constant().map_err(|error| {
            // a panic has left the calls by now
            let calls = match self.panicked_in.is_empty() {
                true => self.open_calls(),
                false => std::mem::take(&mut self.panicked_in),
            };
            ConstError { error, calls }
        })
    }

    fn run_constant(&mut self) -> Result<Value, RunError> {
        self.enter(self.program.program.entry(), &[], None)?;
        for _ in 0..self.program.step_limit {
            if let Some(result) = self.step()? {
                return Ok(result);
            }
        }
        Err(RunError::StepLimit)
    }

    fn open_calls(&self) -> Vec<DefId> {
        self.frames.iter().map(|frame| frame.function).collect()
    }

    /// Whether the type is `Ptr<u8>`, which the host takes as the address of bytes.
    fn points_at_bytes(&self, r#type: TypeId) -> bool {
        let program = self.program.program;
        program.pointee(r#type).is_some_and(|pointee| {
            matches!(
                program.types().get(pointee),
                Type::Primitive(InternalType::U8)
            )
        })
    }

    /// Every `extern "C"` declaration names a function of the host, with its signature.
    fn check_foreign(&self) -> Result<(), RunError> {
        for foreign in self.program.program.foreign_functions() {
            self.check_signature(foreign)?;
        }
        Ok(())
    }

    fn check_signature(&self, foreign: &Foreign) -> Result<(), RunError> {
        let function = host::function(&foreign.symbol)?;
        let target = self.program.target;
        let declared =
            foreign
                .parameters
                .iter()
                .map(|parameter| match self.points_at_bytes(*parameter) {
                    true => Ok(host::Kind::BytePointer),
                    false => self.kind(*parameter).map(host::Kind::Number),
                });
        let expected = function.parameters.iter().map(|parameter| match parameter {
            host::Kind::Number(kind) => host::Kind::Number(target.fixed_width(*kind)),
            host::Kind::BytePointer => host::Kind::BytePointer,
        });
        let declared = declared.collect::<Result<Vec<_>, _>>()?;
        let result = self.kind(foreign.return_type)?;
        if !expected.eq(declared) || result != target.fixed_width(function.result) {
            return Err(RunError::ForeignSignature(foreign.symbol.clone()));
        }
        Ok(())
    }

    /// Runs one block of the innermost call; `Some` once the first function returned.
    fn step(&mut self) -> Result<Option<Value>, RunError> {
        let frame = self.frame()?;
        let block = frame.body.block(frame.block);
        for statement in &block.statements {
            // the storage of every local is there for the whole call
            let StatementKind::Assign { place, value } = &statement.kind else {
                continue;
            };
            let slot = self.slot(place)?;
            // all of the value is computed before any of it is written: it may read what it writes
            let bytes = self.rvalue(value, slot.r#type)?;
            self.store(slot.address, &bytes)?;
        }
        let Some(terminator) = &block.terminator else {
            return Err(RunError::NotSupported("a block without an end"));
        };

        match &terminator.kind {
            TerminatorKind::Goto(target) => self.jump(*target)?,
            TerminatorKind::Switch {
                value,
                r#type,
                cases,
                otherwise,
            } => {
                let target = self.switch(value, *r#type, cases)?.unwrap_or(*otherwise);
                self.jump(target)?;
            }
            TerminatorKind::Call {
                function,
                arguments,
                destination,
                target,
                unwind,
            } => {
                let resume = Resume {
                    destination: self.slot(destination)?,
                    target: *target,
                    unwind: *unwind,
                };
                match self.program.program.foreign(function.function) {
                    Some(foreign) => match self.host_call(foreign, arguments, resume) {
                        Err(RunError::Panicked) => self.panic(RunError::Panicked, *unwind)?,
                        other => other?,
                    },
                    None if self.program.program.is_virtual(function) => {
                        self.virtual_call(function, arguments, resume)?;
                    }
                    None => {
                        let arguments = arguments
                            .iter()
                            .map(|argument| self.operand(argument))
                            .collect::<Result<Vec<_>, _>>()?;
                        self.enter(function, &arguments, Some(resume))?;
                    }
                }
            }
            TerminatorKind::Assert {
                condition,
                expected,
                kind,
                target,
                unwind,
            } => match self.value(condition)? == Value::Bool(*expected) {
                true => self.jump(*target)?,
                false => self.panic(RunError::Panic(*kind), *unwind)?,
            },
            TerminatorKind::Return => return self.leave(),
            TerminatorKind::Resume => self.unwind(Unwind::Continue)?,
            // monomorphization made each of them a call
            TerminatorKind::Drop { .. } => {
                return Err(RunError::NotSupported("a drop that is not a call"));
            }
            TerminatorKind::Unreachable => {
                return Err(RunError::NotSupported("reaching unreachable code"));
            }
        }
        Ok(None)
    }

    fn frame(&self) -> Result<&Frame<'a>, RunError> {
        self.frames
            .last()
            .ok_or(RunError::NotSupported("running without a call"))
    }

    fn jump(&mut self, target: BlockId) -> Result<(), RunError> {
        if let Some(frame) = self.frames.last_mut() {
            frame.block = target;
        }
        Ok(())
    }

    /// Starts to leave the calls for `error`.
    fn panic(&mut self, error: RunError, unwind: Unwind) -> Result<(), RunError> {
        if self.limits.is_some() && self.panicking.is_none() {
            self.panicked_in = self.open_calls();
        }
        if self.panicking.is_none() {
            self.panicked_at = self
                .frames
                .iter()
                .rev()
                .filter_map(|frame| frame.body.block(frame.block).terminator.as_ref())
                .map(|terminator| terminator.span)
                .collect();
        }
        if self.panicking.replace(error).is_some() {
            return Err(RunError::PanicInPanic);
        }
        self.unwind(unwind)
    }

    /// Goes to the next cleanup: that of the innermost call at `unwind`, or of a caller. The run ends with
    /// the panic when there is none.
    fn unwind(&mut self, mut unwind: Unwind) -> Result<(), RunError> {
        loop {
            if let Unwind::Cleanup(block) = unwind {
                return self.jump(block);
            }
            let frame = self.frames.pop();
            let Some(resume) = frame.as_ref().and_then(|frame| frame.resume) else {
                return Err(self
                    .panicking
                    .take()
                    .unwrap_or(RunError::NotSupported("unwinding without a panic")));
            };
            if let Some(frame) = frame {
                self.memory.truncate(frame.mark);
            }
            unwind = resume.unwind;
        }
    }

    /// Starts a call: makes room for the locals and writes the arguments into the parameters.
    fn enter(
        &mut self,
        function: &FunctionRef,
        arguments: &[Vec<u8>],
        resume: Option<Resume>,
    ) -> Result<(), RunError> {
        let depth = self.limits.map_or(MAX_DEPTH, |limits| limits.depth);
        if self.frames.len() >= depth {
            return Err(RunError::StackOverflow);
        }
        if let Some(limits) = self.limits
            && limits.constants.contains(&function.function)
            && self
                .frames
                .iter()
                .any(|frame| frame.function == function.function)
        {
            return Err(RunError::ConstCycle);
        }
        let body = self
            .program
            .program
            .body(function)
            .ok_or(RunError::NoBody(function.function))?;
        if body.parameters().len() != arguments.len() {
            return Err(RunError::NotSupported("running a function with parameters"));
        }
        let Some((entry, _)) = body.blocks().next() else {
            return Err(RunError::NotSupported("a body without blocks"));
        };

        let mark = self.memory.len();
        let mut locals = Vec::new();
        for (id, local) in body.locals() {
            let layout = self.layout(local.r#type)?;
            let address = (self.memory.len() as u64).next_multiple_of(layout.align);
            let end = address
                .checked_add(layout.size)
                .filter(|end| *end <= MAX_MEMORY)
                .ok_or(RunError::StackOverflow)?;
            // both are at most `MAX_MEMORY`
            self.memory.resize(end as usize, 0);
            locals.push((id, address));
        }
        self.frames.push(Frame {
            function: function.function,
            body,
            block: entry,
            locals,
            mark,
            resume,
        });

        for (parameter, argument) in body.parameters().iter().zip(arguments) {
            let slot = self.slot(&Place::local(*parameter))?;
            self.store(slot.address, argument)?;
        }
        Ok(())
    }

    /// Calls what the table of the object that `this` is says for the method. It gets where the value is.
    fn virtual_call(
        &mut self,
        function: &FunctionRef,
        arguments: &[Operand],
        resume: Resume,
    ) -> Result<(), RunError> {
        let mut values = arguments
            .iter()
            .map(|argument| self.operand(argument))
            .collect::<Result<Vec<_>, _>>()?;
        let word_size = self.word() as usize;
        let table = values
            .first_mut()
            .filter(|object| object.len() == 2 * word_size)
            .map(|object| object.split_off(word_size))
            .ok_or(RunError::NotSupported("a method of this object"))?;
        let program = self.program.program;
        let method = usize::try_from(word(&table)?)
            .ok()
            .and_then(|table| program.vtables().get(table))
            .and_then(|table| {
                table
                    .methods
                    .iter()
                    .find(|(method, _)| *method == function.function)
            })
            .map(|(_, run)| run)
            .ok_or(RunError::NotSupported("a method that the object lacks"))?;
        self.enter(method, &values, Some(resume))
    }

    /// Calls the host function with the symbol of `foreign` and goes on in the caller.
    fn host_call(
        &mut self,
        foreign: &Foreign,
        arguments: &[Operand],
        resume: Resume,
    ) -> Result<(), RunError> {
        let function = host::function(&foreign.symbol)?;
        let mut values = Vec::with_capacity(arguments.len());
        for argument in arguments {
            let r#type = self.operand_type(argument)?;
            if self.points_at_bytes(r#type) {
                let address = word(&self.operand(argument)?)?;
                values.push(Value::Uint(address.into()));
            } else {
                values.push(self.value(argument)?);
            }
        }
        let result = self.kind(resume.destination.r#type)?;

        let mut world = host::World {
            stack: &self.memory,
            statics: &self.statics,
            heap: &mut self.heap,
            files: &mut self.files,
            output: &mut *self.output,
            errors: &mut *self.errors,
        };
        let value = (function.call)(&mut world, &values)?;
        self.store(resume.destination.address, &encode(value, result))?;
        match resume.target {
            Some(target) => self.jump(target),
            None => Err(RunError::NotSupported(
                "a return from a call that never returns",
            )),
        }
    }

    /// Ends the innermost call and hands its result to the caller.
    fn leave(&mut self) -> Result<Option<Value>, RunError> {
        let body = self.frame()?.body;
        let slot = self.slot(&Place::local(body.return_local()))?;
        let result = self.load(slot)?;
        let Some(frame) = self.frames.pop() else {
            return Err(RunError::NotSupported("returning without a call"));
        };
        let Some(resume) = frame.resume else {
            // the run ends with what reports the result of `main`, where there is that
            if let Some(report) = self.program.program.report()
                && !std::mem::replace(&mut self.reporting, true)
            {
                self.memory.truncate(frame.mark);
                self.enter(report, &[result], None)?;
                return Ok(None);
            }
            let value = match self.result(slot.r#type, &result) {
                // the value of a constant with parts is not asked for
                Err(RunError::NotSupported(_)) if self.limits.is_some() => Value::None,
                value => value?,
            };
            return match (self.reporting, value) {
                (true, Value::Bool(true)) => Err(RunError::MainFailed),
                (true, _) => Ok(Some(Value::None)),
                (false, value) => Ok(Some(value)),
            };
        };
        self.memory.truncate(frame.mark);

        let Some(target) = resume.target else {
            return Err(RunError::NotSupported(
                "a return from a call that never returns",
            ));
        };
        self.store(resume.destination.address, &result)?;
        self.jump(target)?;
        Ok(None)
    }

    /// What the function that is run returns, as the caller of the interpreter sees it.
    fn result(&self, r#type: TypeId, bytes: &[u8]) -> Result<Value, RunError> {
        if !is_text(self.program.program, r#type) {
            return decode(self.kind(r#type)?, little_endian(bytes));
        }
        let (address, length) = bytes.split_at(bytes.len() / 2);
        let text = self.bytes(word(address)?, word(length)?)?;
        std::str::from_utf8(text)
            .map(|text| Value::Str(text.into()))
            .map_err(|_| RunError::NotSupported("a text that is not UTF-8"))
    }

    /// Where `place` of the innermost call is.
    fn slot(&self, place: &Place) -> Result<Slot, RunError> {
        let frame = self.frame()?;
        let address = frame
            .locals
            .iter()
            .find(|(id, _)| *id == place.local)
            .map(|(_, address)| *address)
            .ok_or(RunError::NotSupported("a local that is not there"))?;
        let mut slot = Slot {
            address,
            r#type: frame.body.local(place.local).r#type,
        };
        for projection in &place.projections {
            slot = match projection {
                Projection::Field { index, .. } => self.field(slot, *index)?,
                Projection::Dereference | Projection::Owned => self.dereference(slot)?,
                Projection::Variant { variant, index, .. } => {
                    self.variant_field(slot, *variant, *index)?
                }
            };
        }
        Ok(slot)
    }

    /// The field of the struct in `slot`.
    fn field(&self, slot: Slot, index: usize) -> Result<Slot, RunError> {
        let Some(Shape::Struct(fields)) = self.shape(slot.r#type) else {
            return Err(RunError::NotSupported("a field of this value"));
        };
        let offset = self.layout(slot.r#type)?.offsets.get(index);
        let (Some(field), Some(offset)) = (fields.get(index), offset) else {
            return Err(RunError::NotSupported("a field that is not there"));
        };
        Ok(Slot {
            address: slot.address + offset,
            r#type: *field,
        })
    }

    /// The field of a variant of the enum in `slot`.
    fn variant_field(&self, slot: Slot, variant: usize, index: usize) -> Result<Slot, RunError> {
        let Some(Shape::Enum(variants)) = self.shape(slot.r#type) else {
            return Err(RunError::NotSupported("a variant of this value"));
        };
        let offsets = self.layout(slot.r#type)?.variants.get(variant);
        let field = variants.get(variant).and_then(|fields| fields.get(index));
        let (Some(field), Some(offset)) = (field, offsets.and_then(|it| it.get(index))) else {
            return Err(RunError::NotSupported("a field that is not there"));
        };
        Ok(Slot {
            address: slot.address + offset,
            r#type: *field,
        })
    }

    /// What the named type `r#type` holds.
    fn shape(&self, r#type: TypeId) -> Option<Shape> {
        shape_in(self.program.program, r#type)
    }

    /// What the pointer in `slot` points at.
    fn dereference(&self, slot: Slot) -> Result<Slot, RunError> {
        let program = self.program.program;
        let r#type = match program.types().get(slot.r#type) {
            Type::Reference { inner, .. } | Type::Pointer(inner) => *inner,
            // `read` and `write` of a `Ptr<T>` or `PtrMut<T>`
            _ => program
                .pointee(slot.r#type)
                .ok_or(RunError::NotSupported("dereferencing this value"))?,
        };
        // a wider pointer has a length too, which is not read yet
        if self.layout(slot.r#type)?.size != self.word() {
            return Err(RunError::NotSupported("dereferencing a slice"));
        }
        let address = word(&self.load(slot)?)?;
        Ok(Slot { address, r#type })
    }

    fn layout(&self, r#type: TypeId) -> Result<&'a Layout, RunError> {
        self.program
            .layouts
            .of(r#type)
            .ok_or(RunError::NotSupported("a type without a layout"))
    }

    /// The bytes of a pointer.
    fn word(&self) -> u64 {
        match self.program.target.pointer_width {
            PointerWidth::Bits32 => 4,
            PointerWidth::Bits64 => 8,
        }
    }

    /// The type of a value without parts.
    fn kind(&self, r#type: TypeId) -> Result<InternalType, RunError> {
        match self.program.program.types().get(r#type) {
            Type::Primitive(primitive) => Ok(self.program.target.fixed_width(*primitive)),
            // a `distinct` number, as the C types are, is read as what it holds
            Type::Named { .. } => match self.shape(r#type) {
                Some(Shape::Distinct(inner)) => self.kind(inner),
                _ => Err(RunError::NotSupported("a value with parts")),
            },
            _ => Err(RunError::NotSupported("a value with parts")),
        }
    }

    /// The `length` bytes at `address`.
    fn bytes(&self, address: u64, length: u64) -> Result<&[u8], RunError> {
        bytes_at(&self.memory, &self.statics, &self.heap, address, length)
    }

    /// The bytes of the value in `slot`.
    fn load(&self, slot: Slot) -> Result<Vec<u8>, RunError> {
        let size = self.layout(slot.r#type)?.size;
        self.bytes(slot.address, size).map(<[u8]>::to_vec)
    }

    /// Writes into the stack or the heap: nothing may change a literal.
    fn store(&mut self, address: u64, bytes: &[u8]) -> Result<(), RunError> {
        if address >= HEAP {
            return self.heap.store(address, bytes);
        }
        if address < NULL_BYTES && !bytes.is_empty() {
            return Err(RunError::OutOfBounds);
        }
        usize::try_from(address)
            .ok()
            .and_then(|start| self.memory.get_mut(start..start.checked_add(bytes.len())?))
            .ok_or(RunError::NotSupported("a reference to memory that is gone"))?
            .copy_from_slice(bytes);
        Ok(())
    }

    /// The bytes of an operand.
    fn operand(&mut self, operand: &Operand) -> Result<Vec<u8>, RunError> {
        match operand {
            Operand::Copy(place) | Operand::Move(place) => self.load(self.slot(place)?),
            Operand::Constant(constant) => self.constant(constant),
        }
    }

    fn constant(&mut self, constant: &Constant) -> Result<Vec<u8>, RunError> {
        match &constant.kind {
            ConstantKind::Unit => Ok(Vec::new()),
            ConstantKind::Variants(count) => {
                let element = self.element_of_slice(constant.r#type)?;
                let layout = self.layout(element)?;
                let bytes = vocab::tags_of(*count, layout.tag, layout.size);
                let address = self.literal_address(&bytes)?;
                let size = self.word();
                let mut slice = encode_word(address, size);
                slice.extend(encode_word(*count as u64, size));
                Ok(slice)
            }
            ConstantKind::Literal(Literal::String(literal))
                if literal.kind == StringKind::Plain
                    && is_text(self.program.program, constant.r#type) =>
            {
                self.slice_of_literal(literal.str.as_bytes())
            }
            ConstantKind::Literal(Literal::Bytes(literal)) => self.slice_of_literal(literal),
            ConstantKind::Literal(literal) => {
                let kind = self.kind(constant.r#type)?;
                Ok(encode(literal_value(literal, kind)?, kind))
            }
        }
    }

    /// `E` of a `&[..]E`.
    fn element_of_slice(&self, r#type: TypeId) -> Result<TypeId, RunError> {
        if let Type::Reference { inner, .. } = self.type_of(r#type)?
            && let Type::Array { element, .. } = self.type_of(*inner)?
        {
            return Ok(*element);
        }
        Err(RunError::NotSupported(
            "a list of variants that is no slice",
        ))
    }

    /// A `&str` or a `[&]u8` of the bytes of a literal: their address and their length.
    fn slice_of_literal(&mut self, text: &[u8]) -> Result<Vec<u8>, RunError> {
        let address = self.literal_address(text)?;
        let size = self.word();
        let mut bytes = encode_word(address, size);
        bytes.extend(encode_word(text.len() as u64, size));
        Ok(bytes)
    }

    /// Where the bytes of a literal are, storing them the first time.
    fn literal_address(&mut self, text: &[u8]) -> Result<u64, RunError> {
        if let Some(address) = self.literals.get(text) {
            return Ok(*address);
        }
        if (self.statics.bytes.len() + text.len()) as u64 > MAX_MEMORY {
            return Err(RunError::NotSupported("this much text"));
        }
        let address = STATICS + self.statics.bytes.len() as u64;
        self.statics.push(text);
        self.literals.insert(text.into(), address);
        Ok(address)
    }

    /// An operand without parts, as operators and checks see it.
    fn value(&mut self, operand: &Operand) -> Result<Value, RunError> {
        let kind = self.operand_kind(operand)?;
        let bytes = self.operand(operand)?;
        decode(kind, little_endian(&bytes))
    }

    /// The type an operand is read as.
    fn operand_kind(&self, operand: &Operand) -> Result<InternalType, RunError> {
        self.kind(self.operand_type(operand)?)
    }

    fn operand_type(&self, operand: &Operand) -> Result<TypeId, RunError> {
        match operand {
            Operand::Copy(place) | Operand::Move(place) => Ok(self.slot(place)?.r#type),
            Operand::Constant(constant) => Ok(constant.r#type),
        }
    }

    /// The bytes of `value`, which is of the type `r#type`.
    fn rvalue(&mut self, value: &Rvalue, r#type: TypeId) -> Result<Vec<u8>, RunError> {
        let value = match value {
            Rvalue::Use(operand) | Rvalue::Anchored { value: operand, .. } => {
                return self.operand(operand);
            }
            Rvalue::Reference { place, .. } => return self.reference(place, r#type),
            Rvalue::Unsize {
                operand,
                from,
                r#type: to,
                ..
            } => return self.unsize(operand, *from, *to),
            Rvalue::Aggregate { fields, .. } | Rvalue::Tuple(fields) => {
                return self.aggregate(fields, r#type);
            }
            Rvalue::Array(elements) => return self.array(elements, r#type),
            // the address, then the length
            Rvalue::ArraySlice { operand, array } => {
                let Type::Array {
                    kind: ArrayKind::Fixed(length),
                    ..
                } = *self.program.program.types().get(*array)
                else {
                    return Err(RunError::NotSupported("a slice of what has no length"));
                };
                let mut bytes = self.operand(operand)?;
                bytes.extend(encode_word(length, self.word()));
                return Ok(bytes);
            }
            Rvalue::Variant {
                variant, fields, ..
            } => return self.variant(*variant, fields, r#type),
            Rvalue::Tag(place) => return self.tag(place),
            Rvalue::SizeOf(of) => {
                return Ok(encode_word(self.layout(*of)?.size, self.word()));
            }
            // the length is the second word, after the address
            Rvalue::Length(slice) => {
                let bytes = self.operand(slice)?;
                return Ok(bytes[self.word() as usize..].to_vec());
            }
            Rvalue::Cast { operand, .. }
                if matches!(self.type_of(r#type)?, Type::Reference { .. }) =>
            {
                return self.operand(operand);
            }
            // the only other cast of a reference gives the pointer of a text: its first word
            Rvalue::Cast { operand, .. }
                if matches!(
                    self.type_of(self.operand_type(operand)?)?,
                    Type::Reference { .. }
                ) =>
            {
                let mut bytes = self.operand(operand)?;
                bytes.truncate(self.word() as usize);
                return Ok(bytes);
            }
            // into or out of a `distinct` type that is no number: the bytes are the same
            Rvalue::Cast { operand, .. }
                if self.kind(r#type).is_err() || self.operand_kind(operand).is_err() =>
            {
                return self.operand(operand);
            }
            Rvalue::Cast { operand, .. } => {
                let value = self.value(operand)?;
                widen(value, self.kind(r#type)?)
            }
            Rvalue::Unary { operator, operand } => {
                operator::unary(*operator, self.value(operand)?)?
            }
            Rvalue::Binary {
                operator,
                left,
                right,
            } => operator::binary(
                *operator,
                self.value(left)?,
                self.value(right)?,
                self.operand_kind(left)?,
            )?,
            Rvalue::Overflows {
                operator,
                left,
                right,
            } => Value::Bool(operator::overflows(
                *operator,
                self.value(left)?,
                self.value(right)?,
                self.operand_kind(left)?,
            )?),
            Rvalue::NegationOverflows(operand) => Value::Bool(operator::negation_overflows(
                self.value(operand)?,
                self.operand_kind(operand)?,
            )),
        };
        Ok(encode(value, self.kind(r#type)?))
    }

    /// The type `r#type` of the crate that is running.
    fn type_of(&self, r#type: TypeId) -> Result<&'a Type, RunError> {
        Ok(self.program.program.types().get(r#type))
    }

    /// The address of `place`, as a value of the reference type `r#type`.
    fn reference(&self, place: &Place, r#type: TypeId) -> Result<Vec<u8>, RunError> {
        let size = self.word();
        if self.layout(r#type)?.size != size {
            // a wide reference borrowed again, as in `&*object` or `&*text`, is the reference itself
            if let Some((Projection::Dereference | Projection::Owned, pointer)) =
                place.projections.split_last()
            {
                let pointer = self.slot(&Place {
                    local: place.local,
                    projections: pointer.to_vec(),
                })?;
                if self.layout(pointer.r#type)?.size == self.layout(r#type)?.size {
                    return self.load(pointer);
                }
            }
            // `&owned` of a `[]T` or of text refers to the elements: the reference is what the owner holds
            let owner = self.slot(place)?;
            if self.owns_elements(owner.r#type) && self.layout(owner.r#type)?.size == size * 2 {
                return self.load(owner);
            }
            return Err(RunError::NotSupported("a reference to a slice"));
        }
        Ok(encode_word(self.slot(place)?.address, size))
    }

    /// Whether `r#type` is `[]T` or `distinct` over one.
    fn owns_elements(&self, r#type: TypeId) -> bool {
        match self.program.program.types().get(r#type) {
            Type::Array { kind, .. } => *kind == ArrayKind::NoLen,
            _ => matches!(
                self.shape(r#type),
                Some(Shape::Distinct(inner)) if self.owns_elements(inner)
            ),
        }
    }

    /// The `dyn Trait` that the reference type `r#type` points at.
    fn object_of(&self, r#type: TypeId) -> Option<TypeId> {
        let types = self.program.program.types();
        let Type::Reference { inner, .. } = types.get(r#type) else {
            return None;
        };
        matches!(types.get(*inner), Type::Dyn { .. }).then_some(*inner)
    }

    /// `operand`, a reference to a `from`, as the object of the type `r#type`.
    fn unsize(
        &mut self,
        operand: &Operand,
        from: TypeId,
        r#type: TypeId,
    ) -> Result<Vec<u8>, RunError> {
        let mut bytes = self.operand(operand)?;
        // one that is upcast keeps its table
        if matches!(self.type_of(from)?, Type::Dyn { .. }) {
            return Ok(bytes);
        }
        let table = self
            .object_of(r#type)
            .and_then(|object| self.program.program.vtable_of(from, object))
            .ok_or(RunError::NotSupported("an object without a table"))?;
        bytes.extend(encode_word(table as u64, self.word()));
        Ok(bytes)
    }

    /// A `[N]T` of the type `r#type`: the elements one after the other.
    fn array(&mut self, elements: &[Operand], r#type: TypeId) -> Result<Vec<u8>, RunError> {
        let size = self.layout(r#type)?.size as usize;
        let mut bytes = Vec::with_capacity(size);
        for element in elements {
            bytes.extend(self.operand(element)?);
        }
        Ok(bytes)
    }

    /// A struct of the type `r#type`, each field at its offset.
    fn aggregate(&mut self, fields: &[Operand], r#type: TypeId) -> Result<Vec<u8>, RunError> {
        let layout = self.layout(r#type)?;
        // at most the size of the local it goes to, which the stack has room for
        let mut bytes = vec![0; layout.size as usize];
        for (field, offset) in fields.iter().zip(&layout.offsets) {
            let value = self.operand(field)?;
            let start = *offset as usize;
            bytes[start..start + value.len()].copy_from_slice(&value);
        }
        Ok(bytes)
    }

    /// The variant `variant` of the enum `r#type`: its tag and then each field at its offset.
    fn variant(
        &mut self,
        variant: usize,
        fields: &[Operand],
        r#type: TypeId,
    ) -> Result<Vec<u8>, RunError> {
        let layout = self.layout(r#type)?;
        let Some(offsets) = layout.variants.get(variant) else {
            return Err(RunError::NotSupported("a variant that is not there"));
        };
        let mut bytes = vec![0; layout.size as usize];
        let tag = encode_word(variant as u64, layout.tag);
        bytes[..tag.len()].copy_from_slice(&tag);
        for (field, offset) in fields.iter().zip(offsets) {
            let value = self.operand(field)?;
            let start = *offset as usize;
            bytes[start..start + value.len()].copy_from_slice(&value);
        }
        Ok(bytes)
    }

    /// Which variant the enum in `place` is, as the bytes of a `u32`.
    fn tag(&mut self, place: &Place) -> Result<Vec<u8>, RunError> {
        let slot = self.slot(place)?;
        let size = self.layout(slot.r#type)?.tag;
        // without a tag there is one variant, the first
        let mut bytes = self.bytes(slot.address, size)?.to_vec();
        bytes.resize(4, 0);
        Ok(bytes)
    }

    /// The block of the case that `value` is.
    fn switch(
        &mut self,
        value: &Operand,
        r#type: TypeId,
        cases: &[SwitchCase],
    ) -> Result<Option<BlockId>, RunError> {
        if is_text(self.program.program, r#type) {
            return self.switch_text(value, cases);
        }
        let value = self.value(value)?;
        let kind = self.kind(r#type)?;
        for case in cases {
            if literal_value(&case.value, kind)? == value {
                return Ok(Some(case.target));
            }
        }
        Ok(None)
    }

    /// The block of the case with the bytes of the `&str` `value`.
    fn switch_text(
        &mut self,
        value: &Operand,
        cases: &[SwitchCase],
    ) -> Result<Option<BlockId>, RunError> {
        let pointer = self.operand(value)?;
        let (address, length) = pointer.split_at(self.word() as usize);
        let text = self.bytes(word(address)?, word(length)?)?;
        let case = cases
            .iter()
            .find(|case| matches!(&case.value, Literal::String(it) if it.str.as_bytes() == text));
        Ok(case.map(|case| case.target))
    }
}

/// The bytes of the string literals, one after the other.
#[derive(Default)]
pub(crate) struct Statics {
    bytes: Vec<u8>,
    /// where each literal ends, in order
    ends: Vec<usize>,
}

impl Statics {
    fn push(&mut self, text: &[u8]) {
        self.bytes.extend_from_slice(text);
        self.ends.push(self.bytes.len());
    }

    /// The bytes of `range`, which stays inside the literal it starts in.
    fn get(&self, range: std::ops::Range<usize>) -> Option<&[u8]> {
        // nothing is read of an empty text, wherever it is
        if range.is_empty() {
            return Some(&[]);
        }
        let literal = self.ends.partition_point(|end| *end <= range.start);
        let end = *self.ends.get(literal)?;
        (range.end <= end).then(|| &self.bytes[range])
    }
}

/// The `length` bytes at `address`, which is in the stack, among the literals or on the heap.
pub(crate) fn bytes_at<'m>(
    stack: &'m [u8],
    statics: &'m Statics,
    heap: &'m Heap,
    address: u64,
    length: u64,
) -> Result<&'m [u8], RunError> {
    if address >= HEAP {
        return heap.bytes(address, length);
    }
    if address < NULL_BYTES && length > 0 {
        return Err(RunError::OutOfBounds);
    }
    let range = |start: u64| {
        let start = usize::try_from(start).ok()?;
        Some(start..start.checked_add(usize::try_from(length).ok()?)?)
    };
    if let Some(start) = address.checked_sub(STATICS) {
        return range(start)
            .and_then(|range| statics.get(range))
            .ok_or(RunError::OutOfBounds);
    }
    // nothing checks borrows yet, so a reference can outlive what it points at
    range(address)
        .and_then(|range| stack.get(range))
        .ok_or(RunError::NotSupported("a reference to memory that is gone"))
}

/// What the named type `r#type` of the program holds.
fn shape_in(program: &mono::Program, r#type: TypeId) -> Option<Shape> {
    let (def, arguments) = match program.types().get(r#type) {
        Type::Named { def, arguments } => (def, arguments),
        // the parts of a tuple are its fields
        Type::Tuple(parts) => return Some(Shape::Struct(parts.iter().copied().collect())),
        _ => return None,
    };
    let arguments: Box<[_]> = arguments.iter().copied().collect();
    program.shape_of(*def, &arguments)
}

/// Whether `r#type` is `&str`: a reference to a `distinct []u8`.
fn is_text(program: &mono::Program, r#type: TypeId) -> bool {
    let types = program.types();
    let Type::Reference { inner, .. } = types.get(r#type) else {
        return false;
    };
    let Some(Shape::Distinct(held)) = shape_in(program, *inner) else {
        return false;
    };
    let Type::Array {
        kind: ArrayKind::NoLen,
        element,
    } = types.get(held)
    else {
        return false;
    };
    matches!(types.get(*element), Type::Primitive(InternalType::U8))
}

/// The number the bytes are, lowest first.
fn little_endian(bytes: &[u8]) -> u128 {
    bytes
        .iter()
        .rev()
        .fold(0, |number, byte| (number << 8) | u128::from(*byte))
}

/// A pointer or a length.
fn word(bytes: &[u8]) -> Result<u64, RunError> {
    u64::try_from(little_endian(bytes)).map_err(|_| RunError::NotSupported("a word this wide"))
}

fn encode_word(value: u64, size: u64) -> Vec<u8> {
    value.to_le_bytes()[..size as usize].to_vec()
}

/// A number as the `kind` that a lossless cast gives it, which holds all its values.
fn widen(value: Value, kind: InternalType) -> Value {
    let float = matches!(kind, InternalType::F32 | InternalType::F64);
    let unsigned = matches!(
        kind,
        InternalType::U8
            | InternalType::U16
            | InternalType::U32
            | InternalType::U64
            | InternalType::U128
            | InternalType::Uint
    );
    match value {
        // once, not through an `f64`: rounding twice can give another number
        Value::Int(value) if kind == InternalType::F32 => Value::Float(f64::from(value as f32)),
        Value::Uint(value) if kind == InternalType::F32 => Value::Float(f64::from(value as f32)),
        Value::Int(value) if float => Value::Float(value as f64),
        Value::Uint(value) if float => Value::Float(value as f64),
        Value::Float(value) if !float => saturate(value, width(kind), unsigned),
        // a signed type that only takes values that are not negative, as `CChar` does into `u8`
        Value::Int(value) if unsigned => Value::Uint(value as u128),
        Value::Uint(value) if !unsigned => Value::Int(value as i128),
        other => other,
    }
}

/// The integer of `bits` bits closest to `value`, towards zero; `NaN` is 0.
fn saturate(value: f64, bits: usize, unsigned: bool) -> Value {
    if unsigned {
        Value::Uint((value as u128).min(u128::MAX >> (128 - bits)))
    } else {
        let max = i128::MAX >> (128 - bits);
        Value::Int((value as i128).clamp(-max - 1, max))
    }
}

/// The bytes of `value` as a `kind`: a wider number is cut off.
fn encode(value: Value, kind: InternalType) -> Vec<u8> {
    let bits = match value {
        // a text is made by `constant`, and no operator gives one
        Value::None | Value::Str(_) => 0,
        Value::Bool(value) => u128::from(value),
        Value::Char(value) => u128::from(u32::from(value)),
        Value::Int(value) => value as u128,
        Value::Uint(value) => value,
        Value::Float(value) if kind == InternalType::F32 => u128::from((value as f32).to_bits()),
        Value::Float(value) => u128::from(value.to_bits()),
    };
    bits.to_le_bytes()[..width(kind) / 8].to_vec()
}

/// The bits a value of a fixed width type has.
pub(crate) fn width(kind: InternalType) -> usize {
    use InternalType::*;
    match kind {
        None | Never => 0,
        Bool | U8 | I8 => 8,
        U16 | I16 => 16,
        U32 | I32 | F32 | Char => 32,
        // `int` and `uint` are replaced by the types of the target before they get here
        U64 | I64 | F64 | Uint | Int => 64,
        U128 | I128 => 128,
    }
}

/// The value the low bits of `bits` are.
fn decode(kind: InternalType, bits: u128) -> Result<Value, RunError> {
    use InternalType::*;
    Ok(match kind {
        None | Never => Value::None,
        Bool => Value::Bool(bits != 0),
        Char => u32::try_from(bits)
            .ok()
            .and_then(char::from_u32)
            .map(Value::Char)
            .ok_or(RunError::NotSupported("a `char` that is none"))?,
        F32 => Value::Float(f64::from(f32::from_bits(bits as u32))),
        F64 => Value::Float(f64::from_bits(bits as u64)),
        U8 | U16 | U32 | U64 | U128 | Uint => Value::Uint(bits),
        I8 | I16 | I32 | I64 | I128 | Int => {
            // extends the sign
            let unused = 128 - width(kind);
            Value::Int(((bits << unused) as i128) >> unused)
        }
    })
}

/// A literal as a value of `kind`.
fn literal_value(literal: &Literal, kind: InternalType) -> Result<Value, RunError> {
    let number = match literal {
        Literal::Bool(value) => return Ok(Value::Bool(*value)),
        Literal::Char(value) => return Ok(Value::Char(*value)),
        Literal::Int(value) => NumberValue::Int(i128::from(*value)),
        Literal::Uint(value) => NumberValue::Uint(*value),
        Literal::Float(value) => NumberValue::Float(*value),
        Literal::Suffixed(suffixed) => suffixed.value,
        Literal::String(_) | Literal::Bytes(_) => {
            return Err(RunError::NotSupported("text"));
        }
    };
    let bits = match number {
        NumberValue::Float(value) if kind == InternalType::F32 => {
            return Ok(Value::Float(f64::from(value as f32)));
        }
        NumberValue::Float(value) => return Ok(Value::Float(value)),
        NumberValue::Int(value) => value as u128,
        NumberValue::Uint(value) => value,
    };
    decode(kind, bits)
}
