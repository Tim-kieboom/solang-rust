//! Runs the blocks of one function after the other. The locals of every call live in one memory, a stack, and
//! the calls are a list of frames, so that deep recursion ends in an error and not in a crash. A value is its
//! bytes, laid out as the target says; only operators and checks read it as a [`Value`].

use std::{collections::HashMap, io::Write};

use ast::{AliasKind, ArrayKind};
use collect::DefId;
use layout::Layout;
use mir::{
    BlockId, Body, Constant, ConstantKind, LocalId, Operand, Place, Projection, Rvalue,
    StatementKind, SwitchCase, TerminatorKind,
};
use thir::{Item, Signature, Type, TypeId};
use vocab::{InternalType, Literal, NumberValue, PointerWidth, StringKind};

use crate::{Program, RunError, Unit, Value, host, operator};

/// The calls that may be open at once.
const MAX_DEPTH: usize = 1 << 16;
/// The bytes the locals of all open calls may take.
const MAX_MEMORY: u64 = 1 << 26;
/// Where the bytes of the literals are: above the stack, and within what a word of 32 bits reaches.
const STATICS: u64 = 1 << 28;

pub(crate) struct Machine<'a, 'o> {
    program: Program<'a>,
    output: &'o mut dyn Write,
    memory: Vec<u8>,
    /// the bytes of the string literals that were read, which no call takes with it
    statics: Vec<u8>,
    /// where in `statics` each literal is, so that one read in a loop is stored once
    literals: HashMap<Box<str>, u64>,
    frames: Vec<Frame<'a>>,
}

/// One call that is running.
struct Frame<'a> {
    /// the crate of the function, which the types of the body are of
    unit: Unit<'a>,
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
}

/// A value in memory.
#[derive(Clone, Copy)]
struct Slot {
    address: u64,
    r#type: TypeId,
}

impl<'a, 'o> Machine<'a, 'o> {
    pub(crate) fn new(program: Program<'a>, output: &'o mut dyn Write) -> Self {
        Self {
            program,
            output,
            memory: Vec::new(),
            statics: Vec::new(),
            literals: HashMap::new(),
            frames: Vec::new(),
        }
    }

    pub(crate) fn run(mut self, function: DefId) -> Result<Value, RunError> {
        self.check_foreign()?;
        self.enter(function, &[], None)?;
        for _ in 0..self.program.step_limit {
            if let Some(result) = self.step()? {
                return Ok(result);
            }
        }
        Err(RunError::StepLimit)
    }

    /// Every `extern "C"` declaration names a function of the host, with its signature.
    fn check_foreign(&self) -> Result<(), RunError> {
        for &unit in &self.program.crates {
            for (_, item) in unit.items.items() {
                if let Item::Function(signature) = item
                    && let Some(foreign) = &signature.foreign
                {
                    self.check_signature(unit, signature, &foreign.symbol)?;
                }
            }
        }
        Ok(())
    }

    fn check_signature(
        &self,
        unit: Unit<'a>,
        signature: &Signature,
        symbol: &str,
    ) -> Result<(), RunError> {
        let function = host::function(symbol)?;
        let target = self.program.target;
        let declared = signature.parameters.iter().map(|parameter| {
            match unit.mir.types().get(parameter.r#type) {
                Type::RawPointer(_) => Ok(host::Kind::BytePointer),
                _ => self.kind_in(unit, parameter.r#type).map(host::Kind::Number),
            }
        });
        let expected = function.parameters.iter().map(|parameter| match parameter {
            host::Kind::Number(kind) => host::Kind::Number(target.fixed_width(*kind)),
            host::Kind::BytePointer => host::Kind::BytePointer,
        });
        let declared = declared.collect::<Result<Vec<_>, _>>()?;
        let result = self.kind_in(unit, signature.return_type)?;
        if !expected.eq(declared) || result != target.fixed_width(function.result) {
            return Err(RunError::ForeignSignature(symbol.into()));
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
                ..
            } => {
                let resume = Resume {
                    destination: self.slot(destination)?,
                    target: *target,
                };
                match self.foreign(*function) {
                    Some(signature) => self.host_call(signature, arguments, resume)?,
                    None => {
                        let arguments = arguments
                            .iter()
                            .map(|argument| self.operand(argument))
                            .collect::<Result<Vec<_>, _>>()?;
                        self.enter(*function, &arguments, Some(resume))?;
                    }
                }
            }
            TerminatorKind::Assert {
                condition,
                expected,
                kind,
                target,
                ..
            } => {
                if self.value(condition)? != Value::Bool(*expected) {
                    // nothing is dropped yet, so there is nothing to unwind
                    return Err(RunError::Panic(*kind));
                }
                self.jump(*target)?;
            }
            TerminatorKind::Return => return self.leave(),
            TerminatorKind::Drop { .. } | TerminatorKind::Resume => {
                return Err(RunError::NotSupported("dropping and unwinding"));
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

    /// The crate of the innermost call.
    fn unit(&self) -> Result<Unit<'a>, RunError> {
        Ok(self.frame()?.unit)
    }

    fn jump(&mut self, target: BlockId) -> Result<(), RunError> {
        if let Some(frame) = self.frames.last_mut() {
            frame.block = target;
        }
        Ok(())
    }

    /// Starts a call: makes room for the locals and writes the arguments into the parameters.
    fn enter(
        &mut self,
        function: DefId,
        arguments: &[Vec<u8>],
        resume: Option<Resume>,
    ) -> Result<(), RunError> {
        if self.frames.len() >= MAX_DEPTH {
            return Err(RunError::StackOverflow);
        }
        let unit = self
            .program
            .crates
            .iter()
            .find(|unit| unit.mir.krate() == function.krate())
            .copied()
            .ok_or(RunError::NoBody(function))?;
        let body = unit.mir.body(function).ok_or(RunError::NoBody(function))?;
        if body.parameters().len() != arguments.len() {
            return Err(RunError::NotSupported("running a function with parameters"));
        }
        let Some((entry, _)) = body.blocks().next() else {
            return Err(RunError::NotSupported("a body without blocks"));
        };

        let mark = self.memory.len();
        let mut locals = Vec::new();
        for (id, local) in body.locals() {
            let layout = unit
                .layouts
                .of(local.r#type)
                .ok_or(RunError::NotSupported("a type without a layout"))?;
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
            unit,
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

    /// The signature of `function`, when it is not written in sol.
    fn foreign(&self, function: DefId) -> Option<&'a Signature> {
        let unit = self
            .program
            .crates
            .iter()
            .find(|unit| unit.mir.krate() == function.krate())?;
        match unit.items.item(function)? {
            Item::Function(signature) if signature.foreign.is_some() => Some(signature),
            _ => None,
        }
    }

    /// Calls the host function with the symbol of `signature` and goes on in the caller.
    fn host_call(
        &mut self,
        signature: &Signature,
        arguments: &[Operand],
        resume: Resume,
    ) -> Result<(), RunError> {
        let Some(foreign) = &signature.foreign else {
            return Err(RunError::NotSupported("a host call of a function of sol"));
        };
        let function = host::function(&foreign.symbol)?;
        let mut values = Vec::with_capacity(arguments.len());
        for argument in arguments {
            let r#type = self.operand_type(argument)?;
            if matches!(self.type_of(r#type)?, Type::RawPointer(_)) {
                let address = word(&self.operand(argument)?)?;
                values.push(Value::Uint(address.into()));
            } else {
                values.push(self.value(argument)?);
            }
        }
        let result = self.kind(resume.destination.r#type)?;

        let (memory, statics) = (&self.memory, &self.statics);
        let bytes = |address, length| bytes_at(memory, statics, address, length);
        let mut world = host::World {
            bytes: &bytes,
            output: &mut *self.output,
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
        let Frame { body, unit, .. } = *self.frame()?;
        let slot = self.slot(&Place::local(body.return_local()))?;
        let result = self.load(slot)?;
        let Some(frame) = self.frames.pop() else {
            return Err(RunError::NotSupported("returning without a call"));
        };
        let Some(resume) = frame.resume else {
            return self.result(unit, slot.r#type, &result).map(Some);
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
    fn result(&self, unit: Unit<'a>, r#type: TypeId, bytes: &[u8]) -> Result<Value, RunError> {
        if !is_text(unit, r#type) {
            return decode(self.kind_in(unit, r#type)?, little_endian(bytes));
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
                Projection::Dereference => self.dereference(slot)?,
            };
        }
        Ok(slot)
    }

    /// The field of the struct in `slot`.
    fn field(&self, slot: Slot, index: usize) -> Result<Slot, RunError> {
        let Type::Named { def, .. } = self.unit()?.mir.types().get(slot.r#type) else {
            return Err(RunError::NotSupported("a field of this value"));
        };
        let Some(Item::Struct(structure)) = self.unit()?.items.shape(*def) else {
            return Err(RunError::NotSupported("a field of this value"));
        };
        let field = structure.fields.get(index);
        let offset = self.layout(slot.r#type)?.offsets.get(index);
        let (Some(field), Some(offset)) = (field, offset) else {
            return Err(RunError::NotSupported("a field that is not there"));
        };
        Ok(Slot {
            address: slot.address + offset,
            r#type: field.r#type,
        })
    }

    /// What the pointer in `slot` points at.
    fn dereference(&self, slot: Slot) -> Result<Slot, RunError> {
        let r#type = match self.unit()?.mir.types().get(slot.r#type) {
            Type::Reference { inner, .. } | Type::Pointer(inner) => *inner,
            _ => return Err(RunError::NotSupported("dereferencing this value")),
        };
        // a wider pointer has a length too, which is not read yet
        if self.layout(slot.r#type)?.size != self.word() {
            return Err(RunError::NotSupported("dereferencing a slice"));
        }
        let address = word(&self.load(slot)?)?;
        Ok(Slot { address, r#type })
    }

    fn layout(&self, r#type: TypeId) -> Result<&'a Layout, RunError> {
        self.unit()?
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

    /// The type of a value without parts, a type of the innermost call.
    fn kind(&self, r#type: TypeId) -> Result<InternalType, RunError> {
        self.kind_in(self.unit()?, r#type)
    }

    fn kind_in(&self, unit: Unit<'a>, r#type: TypeId) -> Result<InternalType, RunError> {
        match unit.mir.types().get(r#type) {
            Type::Primitive(primitive) => Ok(self.program.target.fixed_width(*primitive)),
            // a `distinct` number, as the C types are, is read as what it holds
            Type::Named { def, .. } => match unit.items.shape(*def) {
                Some(Item::Alias(alias)) => self.kind_in(unit, alias.r#type),
                _ => Err(RunError::NotSupported("a value with parts")),
            },
            _ => Err(RunError::NotSupported("a value with parts")),
        }
    }

    /// The `length` bytes at `address`.
    fn bytes(&self, address: u64, length: u64) -> Result<&[u8], RunError> {
        bytes_at(&self.memory, &self.statics, address, length)
    }

    /// The bytes of the value in `slot`.
    fn load(&self, slot: Slot) -> Result<Vec<u8>, RunError> {
        let size = self.layout(slot.r#type)?.size;
        self.bytes(slot.address, size).map(<[u8]>::to_vec)
    }

    /// Writes into the stack: nothing may change a literal.
    fn store(&mut self, address: u64, bytes: &[u8]) -> Result<(), RunError> {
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
            Operand::Copy(place) => self.load(self.slot(place)?),
            Operand::Constant(constant) => self.constant(constant),
        }
    }

    fn constant(&mut self, constant: &Constant) -> Result<Vec<u8>, RunError> {
        match &constant.kind {
            ConstantKind::Unit => Ok(Vec::new()),
            ConstantKind::Literal(Literal::String(literal))
                if literal.kind == StringKind::Plain && is_text(self.unit()?, constant.r#type) =>
            {
                let text: &str = &literal.str;
                let address = self.literal_address(text)?;
                let size = self.word();
                let mut bytes = encode_word(address, size);
                bytes.extend(encode_word(text.len() as u64, size));
                Ok(bytes)
            }
            ConstantKind::Literal(literal) => {
                let kind = self.kind(constant.r#type)?;
                Ok(encode(literal_value(literal, kind)?, kind))
            }
        }
    }

    /// Where the bytes of a string literal are, storing them the first time.
    fn literal_address(&mut self, text: &str) -> Result<u64, RunError> {
        if let Some(address) = self.literals.get(text) {
            return Ok(*address);
        }
        if (self.statics.len() + text.len()) as u64 > MAX_MEMORY {
            return Err(RunError::NotSupported("this much text"));
        }
        let address = STATICS + self.statics.len() as u64;
        self.statics.extend_from_slice(text.as_bytes());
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
            Operand::Copy(place) => Ok(self.slot(place)?.r#type),
            Operand::Constant(constant) => Ok(constant.r#type),
        }
    }

    /// The bytes of `value`, which is of the type `r#type`.
    fn rvalue(&mut self, value: &Rvalue, r#type: TypeId) -> Result<Vec<u8>, RunError> {
        let value = match value {
            Rvalue::Use(operand) => return self.operand(operand),
            Rvalue::Reference { place, .. } => return self.reference(place, r#type),
            Rvalue::Aggregate { fields, .. } => return self.aggregate(fields, r#type),
            // the length is the second word, after the address
            Rvalue::Length(slice) => {
                let bytes = self.operand(slice)?;
                return Ok(bytes[self.word() as usize..].to_vec());
            }
            // the pointer of a text is its first word, and its bytes are the text as it is
            Rvalue::Cast { operand, .. }
                if matches!(self.type_of(r#type)?, Type::RawPointer(_)) =>
            {
                let mut bytes = self.operand(operand)?;
                bytes.truncate(self.word() as usize);
                return Ok(bytes);
            }
            Rvalue::Cast { operand, .. }
                if matches!(self.type_of(r#type)?, Type::Reference { .. }) =>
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
        Ok(self.unit()?.mir.types().get(r#type))
    }

    /// The address of `place`, as a value of the reference type `r#type`.
    fn reference(&self, place: &Place, r#type: TypeId) -> Result<Vec<u8>, RunError> {
        let size = self.word();
        if self.layout(r#type)?.size != size {
            return Err(RunError::NotSupported("a reference to a slice"));
        }
        Ok(encode_word(self.slot(place)?.address, size))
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

    /// The block of the case that `value` is.
    fn switch(
        &mut self,
        value: &Operand,
        r#type: TypeId,
        cases: &[SwitchCase],
    ) -> Result<Option<BlockId>, RunError> {
        let value = self.value(value)?;
        let kind = self.kind(r#type)?;
        for case in cases {
            if literal_value(&case.value, kind)? == value {
                return Ok(Some(case.target));
            }
        }
        Ok(None)
    }
}

/// The `length` bytes at `address`, which is in the stack or among the literals.
fn bytes_at<'m>(
    stack: &'m [u8],
    statics: &'m [u8],
    address: u64,
    length: u64,
) -> Result<&'m [u8], RunError> {
    let (memory, start) = match address.checked_sub(STATICS) {
        Some(start) => (statics, start),
        None => (stack, address),
    };
    let range = usize::try_from(start)
        .ok()
        .zip(usize::try_from(length).ok())
        .and_then(|(start, length)| Some(start..start.checked_add(length)?));
    // nothing checks borrows yet, so a reference can outlive what it points at
    range
        .and_then(|range| memory.get(range))
        .ok_or(RunError::NotSupported("a reference to memory that is gone"))
}

/// Whether `r#type` is `&str`: a reference to a `distinct []u8`.
fn is_text(unit: Unit<'_>, r#type: TypeId) -> bool {
    let types = unit.mir.types();
    let Type::Reference { inner, .. } = types.get(r#type) else {
        return false;
    };
    let Type::Named { def, .. } = types.get(*inner) else {
        return false;
    };
    let Some(Item::Alias(alias)) = unit.items.shape(*def) else {
        return false;
    };
    let Type::Array {
        kind: ArrayKind::NoLen,
        element,
    } = types.get(alias.r#type)
    else {
        return false;
    };
    alias.alias == AliasKind::Distinct
        && matches!(types.get(*element), Type::Primitive(InternalType::U8))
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
        Value::Int(value) if float => Value::Float(value as f64),
        Value::Uint(value) if float => Value::Float(value as f64),
        // a signed type that only takes values that are not negative, as `CChar` does into `u8`
        Value::Int(value) if unsigned => Value::Uint(value as u128),
        Value::Uint(value) if !unsigned => Value::Int(value as i128),
        other => other,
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
