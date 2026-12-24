//! Runs the blocks of one function after the other. The locals of every call live in one memory, a stack, and
//! the calls are a list of frames, so that deep recursion ends in an error and not in a crash.

use collect::DefId;
use mir::{
    BlockId, Body, ConstantKind, LocalId, Operand, Place, Rvalue, SwitchCase, TerminatorKind,
};
use thir::{Type, TypeId};
use vocab::{InternalType, Literal, NumberValue};

use crate::{Program, RunError, Value, operator};

/// The calls that may be open at once.
const MAX_DEPTH: usize = 1 << 16;
/// The bytes the locals of all open calls may take.
const MAX_MEMORY: u64 = 1 << 26;

pub(crate) struct Machine<'a> {
    program: Program<'a>,
    memory: Vec<u8>,
    frames: Vec<Frame<'a>>,
}

/// One call that is running.
struct Frame<'a> {
    body: &'a Body,
    block: BlockId,
    /// where each local starts, in the order of the locals
    locals: Vec<(LocalId, usize)>,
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
    address: usize,
    /// of a fixed width: `int` and `uint` are the types of the target
    kind: InternalType,
}

impl<'a> Machine<'a> {
    pub(crate) fn new(program: Program<'a>) -> Self {
        Self {
            program,
            memory: Vec::new(),
            frames: Vec::new(),
        }
    }

    pub(crate) fn run(mut self, function: DefId) -> Result<Value, RunError> {
        self.enter(function, &[], None)?;
        loop {
            if let Some(result) = self.step()? {
                return Ok(result);
            }
        }
    }

    /// Runs one block of the innermost call; `Some` once the first function returned.
    fn step(&mut self) -> Result<Option<Value>, RunError> {
        let frame = self.frame()?;
        let block = frame.body.block(frame.block);
        for statement in &block.statements {
            let value = self.rvalue(&statement.value)?;
            let slot = self.slot(&statement.place)?;
            self.write(slot, value);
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
                let arguments = arguments
                    .iter()
                    .map(|argument| self.operand(argument))
                    .collect::<Result<Vec<_>, _>>()?;
                let resume = Resume {
                    destination: self.slot(destination)?,
                    target: *target,
                };
                self.enter(*function, &arguments, Some(resume))?;
            }
            TerminatorKind::Assert {
                condition,
                expected,
                kind,
                target,
                ..
            } => {
                if self.operand(condition)? != Value::Bool(*expected) {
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
        arguments: &[Value],
        resume: Option<Resume>,
    ) -> Result<(), RunError> {
        if self.frames.len() >= MAX_DEPTH {
            return Err(RunError::StackOverflow);
        }
        let body = self
            .program
            .mir
            .body(function)
            .ok_or(RunError::NoBody(function))?;
        if body.parameters().len() != arguments.len() {
            return Err(RunError::NotSupported("running a function with parameters"));
        }
        let Some((entry, _)) = body.blocks().next() else {
            return Err(RunError::NotSupported("a body without blocks"));
        };

        let mark = self.memory.len();
        let mut locals = Vec::new();
        for (id, local) in body.locals() {
            let layout = self
                .program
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
            locals.push((id, address as usize));
        }
        self.frames.push(Frame {
            body,
            block: entry,
            locals,
            mark,
            resume,
        });

        for (parameter, value) in body.parameters().iter().zip(arguments) {
            let slot = self.slot(&Place::local(*parameter))?;
            self.write(slot, *value);
        }
        Ok(())
    }

    /// Ends the innermost call and hands its result to the caller.
    fn leave(&mut self) -> Result<Option<Value>, RunError> {
        let body = self.frame()?.body;
        let result = self.slot(&Place::local(body.return_local()))?;
        let result = self.read(result)?;
        let Some(frame) = self.frames.pop() else {
            return Ok(Some(result));
        };
        self.memory.truncate(frame.mark);

        let Some(resume) = frame.resume else {
            return Ok(Some(result));
        };
        let Some(target) = resume.target else {
            return Err(RunError::NotSupported(
                "a return from a call that never returns",
            ));
        };
        self.write(resume.destination, result);
        self.jump(target)?;
        Ok(None)
    }

    /// Where `place` of the innermost call is.
    fn slot(&self, place: &Place) -> Result<Slot, RunError> {
        if !place.projections.is_empty() {
            return Err(RunError::NotSupported("a part of a value"));
        }
        let frame = self.frame()?;
        let address = frame
            .locals
            .iter()
            .find(|(id, _)| *id == place.local)
            .map(|(_, address)| *address)
            .ok_or(RunError::NotSupported("a local that is not there"))?;
        let kind = self.kind(frame.body.local(place.local).r#type)?;
        Ok(Slot { address, kind })
    }

    /// The type of a value without parts.
    fn kind(&self, r#type: TypeId) -> Result<InternalType, RunError> {
        match self.program.mir.types().get(r#type) {
            Type::Primitive(primitive) => Ok(self.program.target.fixed_width(*primitive)),
            _ => Err(RunError::NotSupported("a value with parts")),
        }
    }

    fn read(&self, slot: Slot) -> Result<Value, RunError> {
        let size = width(slot.kind) / 8;
        let mut bytes = [0; 16];
        bytes[..size].copy_from_slice(&self.memory[slot.address..slot.address + size]);
        decode(slot.kind, u128::from_le_bytes(bytes))
    }

    /// Writes as many bytes of `value` as the slot has: a wider number is cut off.
    fn write(&mut self, slot: Slot, value: Value) {
        let size = width(slot.kind) / 8;
        let bits = match value {
            Value::None => 0,
            Value::Bool(value) => u128::from(value),
            Value::Char(value) => u128::from(u32::from(value)),
            Value::Int(value) => value as u128,
            Value::Uint(value) => value,
            Value::Float(value) if slot.kind == InternalType::F32 => {
                u128::from((value as f32).to_bits())
            }
            Value::Float(value) => u128::from(value.to_bits()),
        };
        self.memory[slot.address..slot.address + size].copy_from_slice(&bits.to_le_bytes()[..size]);
    }

    fn operand(&self, operand: &Operand) -> Result<Value, RunError> {
        match operand {
            Operand::Copy(place) => self.read(self.slot(place)?),
            Operand::Constant(constant) => match &constant.kind {
                ConstantKind::Unit => Ok(Value::None),
                ConstantKind::Literal(literal) => {
                    literal_value(literal, self.kind(constant.r#type)?)
                }
            },
        }
    }

    /// The type an operand is read as.
    fn operand_kind(&self, operand: &Operand) -> Result<InternalType, RunError> {
        match operand {
            Operand::Copy(place) => Ok(self.slot(place)?.kind),
            Operand::Constant(constant) => self.kind(constant.r#type),
        }
    }

    fn rvalue(&self, value: &Rvalue) -> Result<Value, RunError> {
        match value {
            Rvalue::Use(operand) => self.operand(operand),
            Rvalue::Unary { operator, operand } => {
                operator::unary(*operator, self.operand(operand)?)
            }
            Rvalue::Binary {
                operator,
                left,
                right,
            } => operator::binary(
                *operator,
                self.operand(left)?,
                self.operand(right)?,
                self.operand_kind(left)?,
            ),
            Rvalue::Overflows {
                operator,
                left,
                right,
            } => operator::overflows(
                *operator,
                self.operand(left)?,
                self.operand(right)?,
                self.operand_kind(left)?,
            )
            .map(Value::Bool),
            Rvalue::NegationOverflows(operand) => Ok(Value::Bool(operator::negation_overflows(
                self.operand(operand)?,
                self.operand_kind(operand)?,
            ))),
            Rvalue::Reference { .. } => Err(RunError::NotSupported("a reference")),
            Rvalue::Aggregate { .. } => Err(RunError::NotSupported("a struct")),
        }
    }

    /// The block of the case that `value` is.
    fn switch(
        &self,
        value: &Operand,
        r#type: TypeId,
        cases: &[SwitchCase],
    ) -> Result<Option<BlockId>, RunError> {
        let value = self.operand(value)?;
        let kind = self.kind(r#type)?;
        for case in cases {
            if literal_value(&case.value, kind)? == value {
                return Ok(Some(case.target));
            }
        }
        Ok(None)
    }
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
