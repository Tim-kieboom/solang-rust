//! The body of one function: an LLVM block for each block of the MIR that can be reached, also by a panic.

mod objects;
mod parts;

use std::collections::{HashMap, HashSet};

use inkwell::basic_block::BasicBlock;
use inkwell::builder::Builder;
use inkwell::types::{BasicMetadataTypeEnum, BasicTypeEnum, IntType};
use inkwell::values::{
    BasicMetadataValueEnum, BasicValueEnum, CallSiteValue, FunctionValue, IntValue, PointerValue,
};
use mir::{
    AssertKind, BlockId, Body, Constant, ConstantKind, FunctionRef, LocalId, Operand, Place,
    Projection, Rvalue, StatementKind, TerminatorKind, Unwind,
};
use thir::{Shape, Shapes, Type, TypeId};
use utils::collections::vec_map::VecMapIndex;
use vocab::{InternalType, Literal, NumberValue, StringKind};

use crate::operator::{Number, number};
use crate::passing::{Passed, Signature};
use crate::{CodegenError, Unit, storage};

/// Writes the body of `function`, which is declared already.
pub(crate) fn define(unit: &mut Unit<'_, '_>, function: &FunctionRef) -> Result<(), CodegenError> {
    let program = unit.program.program;
    let (Some(body), Some(&value)) = (program.body(function), unit.functions.get(function)) else {
        return Err(CodegenError::NotSupported("a function without a body"));
    };
    let start = unit.context.append_basic_block(value, "locals");
    let allocas = unit.context.create_builder();
    allocas.position_at_end(start);
    let signature = unit.signature_of(body)?;
    let mut writer = Writer {
        unit,
        body,
        result: signature.result,
        function: value,
        allocas,
        locals: HashMap::new(),
        marked: storage::marked(body),
        temporaries: Vec::new(),
        reachable: reachable(body),
        blocks: HashMap::new(),
    };
    writer.locals(&signature.parameters)?;
    writer.blocks()?;
    // the locals are all made by now, those of the calls too
    let first = body.blocks().next();
    let first = first.and_then(|(id, _)| writer.blocks.get(&id));
    let Some(&first) = first else {
        return Err(CodegenError::NotSupported("a body without blocks"));
    };
    writer.allocas.build_unconditional_branch(first)?;
    Ok(())
}

/// What the source calls the local, or its number in the printout of the MIR: `_0` is the return value.
/// The locals whose memory may be reached through a pointer: see `Writer::reachable`.
fn reachable(body: &Body) -> HashSet<LocalId> {
    let mut reachable: HashSet<LocalId> = body.parameters().iter().copied().collect();
    reachable.insert(body.return_local());
    for (_, block) in body.blocks() {
        for statement in &block.statements {
            if let StatementKind::Assign {
                value: Rvalue::Reference { place, .. },
                ..
            } = &statement.kind
            {
                reachable.insert(place.local);
            }
        }
    }
    reachable
}

/// Whether `place` reads through a pointer.
fn through_pointer(place: &Place) -> bool {
    place
        .projections
        .iter()
        .any(|it| matches!(it, Projection::Dereference | Projection::Owned))
}

fn local_name(body: &Body, id: LocalId) -> String {
    match &body.local(id).name {
        Some(name) => name.to_string(),
        None => format!("_{}", id.index() - 1),
    }
}

struct Writer<'u, 'c, 'p> {
    unit: &'u mut Unit<'c, 'p>,
    body: &'p Body,
    /// how the function returns its result
    result: Passed<'c>,
    function: FunctionValue<'c>,
    /// writes into the first block, which runs once: an `alloca` in a loop would grow the stack
    allocas: Builder<'c>,
    locals: HashMap<LocalId, PointerValue<'c>>,
    blocks: HashMap<BlockId, BasicBlock<'c>>,
    /// the locals that LLVM is told the storage of
    marked: HashSet<LocalId>,
    /// the memory that the statement being written made for itself
    temporaries: Vec<PointerValue<'c>>,
    /// the locals whose memory something else may point at while they are written: those that are borrowed,
    /// the result and the parameters, whose memory may be the caller's
    reachable: HashSet<LocalId>,
}

impl<'c> Writer<'_, 'c, '_> {
    /// Memory for `size` bytes, called `name` in the LLVM code.
    fn memory(
        &mut self,
        size: u64,
        align: u64,
        name: &str,
    ) -> Result<PointerValue<'c>, CodegenError> {
        let size =
            u32::try_from(size).map_err(|_| CodegenError::NotSupported("a value this large"))?;
        let r#type = self.unit.context.i8_type().array_type(size);
        let memory = self.allocas.build_alloca(r#type, name)?;
        if let Some(instruction) = memory.as_instruction() {
            instruction
                .set_alignment(u32::try_from(align).unwrap_or(1))
                .map_err(|error| CodegenError::Llvm(error.to_string()))?;
        }
        Ok(memory)
    }

    fn memory_of(&mut self, r#type: TypeId, name: &str) -> Result<PointerValue<'c>, CodegenError> {
        let layout = self.layout(r#type)?;
        self.memory(layout.size, layout.align, name)
    }

    /// Memory for a value that only the statement being written needs.
    fn temporary(&mut self, r#type: TypeId, name: &str) -> Result<PointerValue<'c>, CodegenError> {
        let memory = self.memory_of(r#type, name)?;
        if self.layout(r#type)?.size > 0 {
            self.unit.mark(memory, true)?;
            self.temporaries.push(memory);
        }
        Ok(memory)
    }

    /// The statement is done with its memory.
    fn end_temporaries(&mut self) -> Result<(), CodegenError> {
        for memory in std::mem::take(&mut self.temporaries) {
            self.unit.mark(memory, false)?;
        }
        Ok(())
    }

    /// Tells LLVM that the storage of `local` begins or ends, when that is known for each of its uses.
    fn storage(&mut self, local: LocalId, begins: bool) -> Result<(), CodegenError> {
        let size = self.layout(self.body.local(local).r#type)?.size;
        match self.locals.get(&local) {
            Some(&memory) if size > 0 && self.marked.contains(&local) => {
                self.unit.mark(memory, begins)
            }
            _ => Ok(()),
        }
    }

    /// What stays in memory is where the caller says; the other locals are made here, and the parameters that
    /// come as themselves written to theirs.
    fn locals(&mut self, parameters: &[Passed<'c>]) -> Result<(), CodegenError> {
        let body = self.body;
        let mut arguments = self.function.get_param_iter();
        if matches!(self.result, Passed::Memory) {
            self.given_in_memory(body.return_local(), arguments.next())?;
        }
        for (&local, passed) in body.parameters().iter().zip(parameters) {
            let Passed::Direct(parts) = passed else {
                self.given_in_memory(local, arguments.next())?;
                continue;
            };
            let name = local_name(body, local);
            let values: Vec<_> = arguments.by_ref().take(parts.len()).collect();
            for (index, value) in values.iter().enumerate() {
                match values.len() {
                    1 => value.set_name(&name),
                    _ => value.set_name(&format!("{name}.{index}")),
                }
            }
            let memory = self.memory_of(body.local(local).r#type, &format!("{name}.addr"))?;
            self.unit.store(&self.allocas, memory, parts, &values)?;
            self.locals.insert(local, memory);
        }
        for (id, local) in body.locals() {
            if !self.locals.contains_key(&id) {
                let memory = self.memory_of(local.r#type, &local_name(body, id))?;
                self.locals.insert(id, memory);
            }
        }
        Ok(())
    }

    /// `local` is where `argument` says.
    fn given_in_memory(
        &mut self,
        local: LocalId,
        argument: Option<BasicValueEnum<'c>>,
    ) -> Result<(), CodegenError> {
        let Some(BasicValueEnum::PointerValue(memory)) = argument else {
            return Err(CodegenError::NotSupported(
                "a parameter without an argument",
            ));
        };
        memory.set_name(&local_name(self.body, local));
        self.locals.insert(local, memory);
        Ok(())
    }

    fn blocks(&mut self) -> Result<(), CodegenError> {
        let body = self.body;
        let mut reached = HashSet::new();
        let mut pending: Vec<_> = body.blocks().next().map(|(id, _)| id).into_iter().collect();
        let mut order = Vec::new();
        while let Some(id) = pending.pop() {
            if !reached.insert(id) {
                continue;
            }
            order.push(id);
            // the number it has in the printout of the MIR
            let name = format!("bb{}", id.index() - 1);
            let block = self.unit.context.append_basic_block(self.function, &name);
            self.blocks.insert(id, block);
            let terminator = body.block(id).terminator.as_ref();
            if let Some(
                TerminatorKind::Assert {
                    unwind: Unwind::Cleanup(cleanup),
                    ..
                }
                | TerminatorKind::Call {
                    unwind: Unwind::Cleanup(cleanup),
                    ..
                },
            ) = terminator.map(|it| &it.kind)
            {
                pending.push(*cleanup);
            }
            match terminator.map(|it| &it.kind) {
                Some(TerminatorKind::Goto(target))
                | Some(TerminatorKind::Assert { target, .. })
                | Some(TerminatorKind::Drop { target, .. }) => pending.push(*target),
                Some(TerminatorKind::Call { target, .. }) => pending.extend(*target),
                Some(TerminatorKind::Switch {
                    cases, otherwise, ..
                }) => {
                    pending.extend(cases.iter().map(|case| case.target));
                    pending.push(*otherwise);
                }
                _ => {}
            }
        }
        for id in order {
            let block = self.target(id)?;
            self.unit.builder.position_at_end(block);
            for statement in &body.block(id).statements {
                match &statement.kind {
                    StatementKind::Assign { place, value } => {
                        let (address, r#type) = self.place(place)?;
                        self.assign(address, r#type, value, place)?;
                        self.end_temporaries()?;
                    }
                    StatementKind::StorageLive(local) => self.storage(*local, true)?,
                    StatementKind::StorageDead(local) => self.storage(*local, false)?,
                    StatementKind::Forget(_) => {}
                }
            }
            let Some(terminator) = &body.block(id).terminator else {
                return Err(CodegenError::NotSupported("a block without an end"));
            };
            self.terminator(&terminator.kind)?;
            // those of a jump on a text, which are in use to the end
            self.temporaries.clear();
        }
        Ok(())
    }

    fn target(&self, block: BlockId) -> Result<BasicBlock<'c>, CodegenError> {
        self.blocks
            .get(&block)
            .copied()
            .ok_or(CodegenError::NotSupported("a jump to nowhere"))
    }

    fn layout(&self, r#type: TypeId) -> Result<&layout::Layout, CodegenError> {
        self.unit.layout(r#type)
    }

    fn type_of(&self, r#type: TypeId) -> &Type {
        self.unit.program.program.types().get(r#type)
    }

    /// What a value without parts is; a `distinct` one is what it holds.
    fn kind(&self, r#type: TypeId) -> Result<InternalType, CodegenError> {
        let parts = CodegenError::NotSupported("a value with parts");
        match self.type_of(r#type) {
            Type::Primitive(primitive) => Ok(self.unit.program.target.fixed_width(*primitive)),
            Type::Named { def, arguments } => {
                let arguments: Box<[_]> = arguments.iter().copied().collect();
                match self.unit.program.program.shape_of(*def, &arguments) {
                    Some(Shape::Distinct(inner)) => self.kind(inner),
                    _ => Err(parts),
                }
            }
            _ => Err(parts),
        }
    }

    /// The integer type with the bytes of `r#type`.
    fn integer(&self, r#type: TypeId) -> Result<IntType<'c>, CodegenError> {
        let context = self.unit.context;
        Ok(match self.layout(r#type)?.size {
            1 => context.i8_type(),
            2 => context.i16_type(),
            4 => context.i32_type(),
            8 => context.i64_type(),
            16 => context.i128_type(),
            _ => return Err(CodegenError::NotSupported("a number of this size")),
        })
    }

    /// `bytes` after `address`.
    fn offset(
        &mut self,
        address: PointerValue<'c>,
        bytes: u64,
    ) -> Result<PointerValue<'c>, CodegenError> {
        let context = self.unit.context;
        let bytes = context.i64_type().const_int(bytes, false);
        // SAFETY: within the value that `address` is the start of, by its layout
        let moved = unsafe {
            self.unit
                .builder
                .build_gep(context.i8_type(), address, &[bytes], "")?
        };
        Ok(moved)
    }

    fn operand_type(&mut self, operand: &Operand) -> Result<TypeId, CodegenError> {
        match operand {
            Operand::Copy(place) | Operand::Move(place) => Ok(self.place(place)?.1),
            Operand::Constant(constant) => Ok(constant.r#type),
        }
    }

    /// Where the bytes of `operand` are.
    fn address(&mut self, operand: &Operand) -> Result<PointerValue<'c>, CodegenError> {
        match operand {
            Operand::Copy(place) | Operand::Move(place) => Ok(self.place(place)?.0),
            Operand::Constant(constant) => {
                let memory = self.temporary(constant.r#type, "constant")?;
                self.constant(constant, memory)?;
                Ok(memory)
            }
        }
    }

    /// Writes `operand`, of the type `r#type`, at `into`: a constant straight there, a place copied.
    fn write(
        &mut self,
        into: PointerValue<'c>,
        operand: &Operand,
        r#type: TypeId,
    ) -> Result<(), CodegenError> {
        match operand {
            Operand::Constant(constant) => self.constant(constant, into),
            Operand::Copy(place) | Operand::Move(place) => {
                let from = self.place(place)?.0;
                self.copy(into, from, r#type)
            }
        }
    }

    /// Whether no part of `parts` can be read from the memory of `place`, so that a value made of them can be
    /// written straight there: one that reads the local of `place`, or reads through a pointer where something
    /// may point at that local, is made beside it first.
    fn apart(&self, place: &Place, parts: &[Operand]) -> bool {
        let written = place.local;
        let pointed_at = through_pointer(place) || self.reachable.contains(&written);
        parts.iter().all(|part| match part {
            Operand::Constant(_) => true,
            Operand::Copy(read) | Operand::Move(read) => {
                read.local != written && !(pointed_at && through_pointer(read))
            }
        })
    }

    /// Writes the bytes of `constant` at `into`.
    fn constant(
        &mut self,
        constant: &Constant,
        into: PointerValue<'c>,
    ) -> Result<(), CodegenError> {
        match &constant.kind {
            ConstantKind::Unit => Ok(()),
            ConstantKind::Variants(count) => self.slice_of_variants(*count, constant.r#type, into),
            ConstantKind::Literal(Literal::String(literal))
                if literal.kind == StringKind::Plain =>
            {
                self.slice_of_literal(literal.str.as_bytes(), into)
            }
            ConstantKind::Literal(Literal::Bytes(literal)) => self.slice_of_literal(literal, into),
            ConstantKind::Literal(literal) => {
                let value = self.literal(literal, constant.r#type)?;
                self.unit.builder.build_store(into, value)?;
                Ok(())
            }
        }
    }

    /// A `&str` or a `[&]u8` of the bytes of a literal: their address and then their length.
    fn slice_of_literal(
        &mut self,
        text: &[u8],
        into: PointerValue<'c>,
    ) -> Result<(), CodegenError> {
        let pointer = self.unit.text(text)?;
        self.unit.builder.build_store(into, pointer)?;
        let length = self.unit.context.i64_type();
        let length = length.const_int(text.len() as u64, false);
        let second = self.offset(into, 8)?;
        self.unit.builder.build_store(second, length)?;
        Ok(())
    }

    /// The slice of all `count` variants of an enum, which are tags in static memory.
    fn slice_of_variants(
        &mut self,
        count: usize,
        r#type: TypeId,
        into: PointerValue<'c>,
    ) -> Result<(), CodegenError> {
        let element = self.element_of_slice(r#type)?;
        let layout = self.layout(element)?;
        let bytes = vocab::tags_of(count, layout.tag, layout.size);
        let pointer = self.unit.text(&bytes)?;
        self.unit.builder.build_store(into, pointer)?;
        let length = self.unit.context.i64_type().const_int(count as u64, false);
        let second = self.offset(into, 8)?;
        self.unit.builder.build_store(second, length)?;
        Ok(())
    }

    /// `E` of a `&[..]E`.
    fn element_of_slice(&self, r#type: TypeId) -> Result<TypeId, CodegenError> {
        if let Type::Reference { inner, .. } = self.type_of(r#type)
            && let Type::Array { element, .. } = self.type_of(*inner)
        {
            return Ok(*element);
        }
        Err(CodegenError::NotSupported(
            "a list of variants that is no slice",
        ))
    }

    /// The bits of a number, a `bool` or a `char`.
    fn literal(&mut self, literal: &Literal, r#type: TypeId) -> Result<IntValue<'c>, CodegenError> {
        let kind = self.kind(r#type)?;
        let value = match literal {
            Literal::Bool(value) => NumberValue::Uint(u128::from(*value)),
            Literal::Char(value) => NumberValue::Uint(u128::from(u32::from(*value))),
            Literal::Int(value) => NumberValue::Int(i128::from(*value)),
            Literal::Uint(value) => NumberValue::Uint(*value),
            Literal::Float(value) => NumberValue::Float(*value),
            Literal::Suffixed(suffixed) => suffixed.value,
            Literal::String(_) | Literal::Bytes(_) => {
                return Err(CodegenError::NotSupported("this text"));
            }
        };
        let float = |value: f64| match kind {
            InternalType::F32 => u128::from((value as f32).to_bits()),
            _ => u128::from(value.to_bits()),
        };
        let bits = match value {
            NumberValue::Float(value) => float(value),
            NumberValue::Int(value) if number(kind) == Number::Float => float(value as f64),
            NumberValue::Uint(value) if number(kind) == Number::Float => float(value as f64),
            NumberValue::Int(value) => value as u128,
            NumberValue::Uint(value) => value,
        };
        let integer = self.integer(r#type)?;
        Ok(integer.const_int_arbitrary_precision(&[bits as u64, (bits >> 64) as u64]))
    }

    /// The value of an operand without parts.
    fn value(&mut self, operand: &Operand) -> Result<IntValue<'c>, CodegenError> {
        if let Operand::Constant(constant) = operand
            && let ConstantKind::Literal(literal) = &constant.kind
        {
            return self.literal(literal, constant.r#type);
        }
        let r#type = self.operand_type(operand)?;
        let integer = self.integer(r#type)?;
        let address = self.address(operand)?;
        Ok(self
            .unit
            .builder
            .build_load(integer, address, "")?
            .into_int_value())
    }

    fn number(&mut self, operand: &Operand) -> Result<Number, CodegenError> {
        let r#type = self.operand_type(operand)?;
        Ok(number(self.kind(r#type)?))
    }

    /// Copies a value of `r#type`. The two places may overlap.
    fn copy(
        &mut self,
        into: PointerValue<'c>,
        from: PointerValue<'c>,
        r#type: TypeId,
    ) -> Result<(), CodegenError> {
        let layout = self.layout(r#type)?;
        let (size, align) = (layout.size, layout.align);
        self.copy_bytes(into, from, size, align)
    }

    /// Copies `size` bytes, which may overlap, between two places that are both aligned to `align`.
    fn copy_bytes(
        &mut self,
        into: PointerValue<'c>,
        from: PointerValue<'c>,
        size: u64,
        align: u64,
    ) -> Result<(), CodegenError> {
        if size > 0 {
            let size = self.unit.context.i64_type().const_int(size, false);
            let align = u32::try_from(align).unwrap_or(1);
            self.unit
                .builder
                .build_memmove(into, align, from, align, size)?;
        }
        Ok(())
    }

    /// Copies the first bytes of `operand`, as many as the type `r#type` of `into` has. The two types may be
    /// aligned differently.
    fn copy_start(
        &mut self,
        into: PointerValue<'c>,
        r#type: TypeId,
        operand: &Operand,
    ) -> Result<(), CodegenError> {
        let source = self.operand_type(operand)?;
        let align = self.layout(source)?.align;
        let layout = self.layout(r#type)?;
        let (size, align) = (layout.size, layout.align.min(align));
        let from = self.address(operand)?;
        self.copy_bytes(into, from, size, align)
    }

    /// `into = value`, where `into` is of the type `r#type`.
    fn assign(
        &mut self,
        into: PointerValue<'c>,
        r#type: TypeId,
        value: &Rvalue,
        place: &Place,
    ) -> Result<(), CodegenError> {
        let size = self.layout(r#type)?.size;
        let result = match value {
            Rvalue::Use(operand) | Rvalue::Anchored { value: operand, .. } => {
                return self.write(into, operand, r#type);
            }
            Rvalue::Reference { place, .. } => return self.reference(into, place, size),
            Rvalue::SizeOf(of) => {
                let size = self.layout(*of)?.size;
                self.unit.context.i64_type().const_int(size, false)
            }
            // the length is the second word, after the address
            Rvalue::Length(slice) => {
                let from = self.address(slice)?;
                let from = self.offset(from, 8)?;
                return self.copy(into, from, r#type);
            }
            Rvalue::Cast { operand, .. } => return self.cast(into, r#type, operand),
            Rvalue::Unary { operator, operand } => {
                let number = self.number(operand)?;
                let value = self.value(operand)?;
                self.unit.unary(*operator, value, number)?
            }
            Rvalue::Binary {
                operator,
                left,
                right,
            }
            | Rvalue::Overflows {
                operator,
                left,
                right,
            } => {
                let number = self.number(left)?;
                let amount = self.number(right)?;
                let (first, second) = (self.value(left)?, self.value(right)?);
                match value {
                    Rvalue::Binary { .. } => {
                        self.unit.binary(*operator, first, second, number, amount)?
                    }
                    _ => {
                        let bit = self
                            .unit
                            .overflows(*operator, first, second, number, amount)?;
                        self.unit.byte(bit)?
                    }
                }
            }
            Rvalue::NegationOverflows(operand) => {
                let value = self.value(operand)?;
                let smallest = self.unit.smallest(value.get_type())?;
                let bit = self.unit.builder.build_int_compare(
                    inkwell::IntPredicate::EQ,
                    value,
                    smallest,
                    "",
                )?;
                self.unit.byte(bit)?
            }
            Rvalue::Unsize {
                operand,
                from,
                r#type: object,
                ..
            } => return self.unsize(into, operand, *from, *object),
            Rvalue::Array(elements) => {
                let apart = self.apart(place, elements);
                return self.array(into, r#type, elements, apart);
            }
            Rvalue::ArraySlice { operand, array } => {
                return self.array_slice(into, operand, *array);
            }
            Rvalue::Aggregate { fields, .. } | Rvalue::Tuple(fields) => {
                let apart = self.apart(place, fields);
                return self.assemble(into, r#type, None, fields, apart);
            }
            Rvalue::Variant {
                variant, fields, ..
            } => {
                let apart = self.apart(place, fields);
                return self.assemble(into, r#type, Some(*variant), fields, apart);
            }
            Rvalue::Tag(place) => return self.tag(into, place),
        };
        self.unit.builder.build_store(into, result)?;
        Ok(())
    }

    fn cast(
        &mut self,
        into: PointerValue<'c>,
        r#type: TypeId,
        operand: &Operand,
    ) -> Result<(), CodegenError> {
        // a `distinct none` has no bytes to write
        if self.layout(r#type)?.size == 0 {
            return Ok(());
        }
        let from = self.operand_type(operand)?;
        let references = matches!(self.type_of(r#type), Type::Reference { .. })
            || matches!(self.type_of(from), Type::Reference { .. });
        let numbers = self.kind(r#type).and_then(|to| Ok((self.kind(from)?, to)));
        let Ok((source, target)) = numbers else {
            // into or out of a `distinct` type, or the pointer of a text: the first bytes are the same
            return self.copy_start(into, r#type, operand);
        };
        if references {
            return self.copy_start(into, r#type, operand);
        }
        let (source, target) = (number(source), number(target));
        let value = self.value(operand)?;
        let wanted = self.integer(r#type)?;
        let context = self.unit.context;
        let float = match wanted.get_bit_width() {
            32 => context.f32_type(),
            _ => context.f64_type(),
        };
        let result = match (source, target) {
            (Number::Float, Number::Float) => {
                let value = self.unit.float_of(value)?;
                let cast = self.unit.builder.build_float_cast(value, float, "")?;
                self.unit.bits_of(cast)?
            }
            (Number::Signed, Number::Float) => {
                let cast = self
                    .unit
                    .builder
                    .build_signed_int_to_float(value, float, "")?;
                self.unit.bits_of(cast)?
            }
            (_, Number::Float) => {
                let cast = self
                    .unit
                    .builder
                    .build_unsigned_int_to_float(value, float, "")?;
                self.unit.bits_of(cast)?
            }
            (Number::Float, _) => {
                let value = self.unit.float_of(value)?;
                self.unit
                    .saturating_int(value, wanted, target == Number::Signed)?
            }
            _ => self.unit.builder.build_int_cast_sign_flag(
                value,
                wanted,
                source == Number::Signed,
                "",
            )?,
        };
        self.unit.builder.build_store(into, result)?;
        Ok(())
    }

    fn terminator(&mut self, terminator: &TerminatorKind) -> Result<(), CodegenError> {
        match terminator {
            TerminatorKind::Goto(target) => {
                let target = self.target(*target)?;
                self.unit.builder.build_unconditional_branch(target)?;
            }
            TerminatorKind::Switch {
                value,
                r#type,
                cases,
                otherwise,
            } if self.is_text(*r#type) => self.switch_text(value, cases, *otherwise)?,
            TerminatorKind::Switch {
                value,
                r#type,
                cases,
                otherwise,
            } => {
                let value = self.value(value)?;
                let mut targets = Vec::new();
                for case in cases.iter() {
                    let case_value = self.literal(&case.value, *r#type)?;
                    targets.push((case_value, self.target(case.target)?));
                }
                let otherwise = self.target(*otherwise)?;
                self.unit.builder.build_switch(value, otherwise, &targets)?;
            }
            TerminatorKind::Call {
                function,
                arguments,
                destination,
                target,
                unwind,
            } => {
                // what `panic` of `std` ends in
                let foreign = self.unit.program.program.foreign(function.function);
                if foreign.is_some_and(|foreign| &*foreign.symbol == "solPanic") {
                    self.unit.panic("")?;
                    return self.unwind(*unwind);
                }
                self.call(function, arguments, destination, *unwind)?;
                self.end_temporaries()?;
                match target {
                    Some(target) => {
                        let target = self.target(*target)?;
                        self.unit.builder.build_unconditional_branch(target)?;
                    }
                    None => {
                        self.unit.builder.build_unreachable()?;
                    }
                }
            }
            TerminatorKind::Assert {
                condition,
                expected,
                kind,
                target,
                unwind,
            } => {
                let value = self.value(condition)?;
                let wanted = value.get_type().const_int(u64::from(*expected), false);
                let holds = self.unit.builder.build_int_compare(
                    inkwell::IntPredicate::EQ,
                    value,
                    wanted,
                    "",
                )?;
                let target = self.target(*target)?;
                let failed = self
                    .unit
                    .context
                    .append_basic_block(self.function, "failed");
                self.unit
                    .builder
                    .build_conditional_branch(holds, target, failed)?;
                self.unit.builder.position_at_end(failed);
                self.unit.panic(match kind {
                    AssertKind::Overflow => "panic: arithmetic overflow\n",
                    AssertKind::DivideByZero => "panic: division by zero\n",
                    AssertKind::ShiftOverflow => "panic: shift overflow\n",
                })?;
                self.unwind(*unwind)?;
            }
            TerminatorKind::Return => self.leave(false)?,
            // the end of the cleanup of a panic
            TerminatorKind::Resume => self.leave(true)?,
            TerminatorKind::Unreachable => {
                self.unit.builder.build_unreachable()?;
            }
            // monomorphization made each of them a call
            TerminatorKind::Drop { .. } => {
                return Err(CodegenError::NotSupported("a drop that is not a call"));
            }
        }
        Ok(())
    }

    /// Returns from the function, which says whether that is for a panic.
    fn leave(&mut self, panicking: bool) -> Result<(), CodegenError> {
        let result = self
            .locals
            .get(&self.body.return_local())
            .ok_or(CodegenError::NotSupported("a function without a result"))?;
        self.unit.leave(&self.result, *result, panicking)
    }

    /// Goes where a panic goes from here.
    fn unwind(&mut self, unwind: Unwind) -> Result<(), CodegenError> {
        match unwind {
            Unwind::Continue => self.leave(true),
            Unwind::Cleanup(block) => {
                let block = self.target(block)?;
                self.unit.builder.build_unconditional_branch(block)?;
                Ok(())
            }
        }
    }

    /// Goes to `unwind` when the function of sol that was called is left for a panic, and goes on otherwise.
    fn check(&mut self, call: CallSiteValue<'c>, unwind: Unwind) -> Result<(), CodegenError> {
        let left = self.unit.left(call)?;
        let panicked = self
            .unit
            .context
            .append_basic_block(self.function, "panicked");
        let returned = self
            .unit
            .context
            .append_basic_block(self.function, "returned");
        self.unit
            .builder
            .build_conditional_branch(left, panicked, returned)?;
        self.unit.builder.position_at_end(panicked);
        self.unwind(unwind)?;
        self.unit.builder.position_at_end(returned);
        Ok(())
    }

    fn call(
        &mut self,
        function: &FunctionRef,
        arguments: &[Operand],
        destination: &Place,
        unwind: Unwind,
    ) -> Result<(), CodegenError> {
        let program = self.unit.program.program;
        let (into, result) = self.place(destination)?;
        if program.is_virtual(function) {
            return self.virtual_call(function, arguments, into, result, unwind);
        }
        let size = self.layout(result)?.size;
        if let Some(foreign) = program.foreign(function.function) {
            let mut types: Vec<BasicMetadataTypeEnum> = Vec::new();
            let mut values: Vec<BasicMetadataValueEnum> = Vec::new();
            for argument in arguments {
                let r#type = self.operand_type(argument)?;
                if program.pointee(r#type).is_some() {
                    let pointer = self.unit.pointer();
                    let address = self.address(argument)?;
                    let value = self.unit.builder.build_load(pointer, address, "")?;
                    types.push(pointer.into());
                    values.push(value.into());
                } else if let Some(float) = self.unit.c_float(r#type) {
                    // C takes a floating point number in other registers than an integer
                    let address = self.address(argument)?;
                    let value = self.unit.builder.build_load(float, address, "")?;
                    types.push(float.into());
                    values.push(value.into());
                } else {
                    let value = self.value(argument)?;
                    types.push(value.get_type().into());
                    values.push(value.into());
                }
            }
            let wanted: Option<BasicTypeEnum> = match (size, self.unit.c_float(result)) {
                (0, _) => None,
                (_, Some(float)) => Some(float.into()),
                (_, None) => Some(self.integer(result)?.into()),
            };
            let external = self.unit.external(&foreign.symbol, &types, wanted)?;
            let call = self.unit.builder.build_call(external, &values, "")?;
            if let Some(value) = call.try_as_basic_value().basic() {
                self.unit.builder.build_store(into, value)?;
            }
            return Ok(());
        }
        let callee = self.unit.function(function)?;
        let mut types = Vec::new();
        for argument in arguments {
            types.push(self.operand_type(argument)?);
        }
        // a function that never returns was made without a result, whatever the call would do with one
        let never = program
            .body(function)
            .map(|body| body.local(body.return_local()).r#type);
        let never = never.filter(|&it| {
            matches!(
                program.types().get(it),
                Type::Primitive(InternalType::Never)
            )
        });
        let result = never.unwrap_or(result);
        let signature = self.unit.signature(types, result)?;
        let (mut values, returned) = self.returned(&signature, result)?;
        for (argument, passed) in arguments.iter().zip(&signature.parameters) {
            values.extend(self.argument(argument, passed)?);
        }
        let call = self.unit.builder.build_call(callee, &values, "")?;
        self.check(call, unwind)?;
        self.finish_call(call, &signature, returned, into, result)
    }

    /// The first arguments of a call, and the memory they give its result, which is not where the result is
    /// wanted: the function may still read that.
    fn returned(
        &mut self,
        signature: &Signature<'c>,
        result: TypeId,
    ) -> Result<(Vec<BasicMetadataValueEnum<'c>>, Option<PointerValue<'c>>), CodegenError> {
        Ok(match signature.result {
            Passed::Direct(_) => (Vec::new(), None),
            Passed::Memory => {
                let memory = self.temporary(result, "result")?;
                (vec![memory.into()], Some(memory))
            }
        })
    }

    /// Writes the result of `call`, of the type `result`, to `into`; `returned` is the memory it has, if any.
    fn finish_call(
        &mut self,
        call: CallSiteValue<'c>,
        signature: &Signature<'c>,
        returned: Option<PointerValue<'c>>,
        into: PointerValue<'c>,
        result: TypeId,
    ) -> Result<(), CodegenError> {
        match returned {
            Some(returned) => self.copy(into, returned, result),
            None => self.unit.keep(call, &signature.result, into),
        }
    }

    /// `argument` as the function that is called gets it. That one may write its parameters, so what stays in
    /// memory is copied.
    fn argument(
        &mut self,
        argument: &Operand,
        passed: &Passed<'c>,
    ) -> Result<Vec<BasicMetadataValueEnum<'c>>, CodegenError> {
        let from = self.address(argument)?;
        if matches!(passed, Passed::Direct(_)) {
            return self.unit.given(from, passed);
        }
        let r#type = self.operand_type(argument)?;
        let copy = self.temporary(r#type, "argument")?;
        self.copy(copy, from, r#type)?;
        self.unit.given(copy, passed)
    }
}
