//! How a value goes into a function of sol and back out. One of at most two words goes as itself, a value of
//! LLVM for each word; a larger one stays in memory, and the function gets where that is.
//!
//! The caller and the function only have the type in common, also for a call through an object, so the type alone
//! decides.

use ast::ArrayKind;
use inkwell::builder::Builder;
use inkwell::types::{BasicMetadataTypeEnum, BasicTypeEnum, FunctionType, PointerType, StructType};
use inkwell::values::{
    BasicMetadataValueEnum, BasicValue, BasicValueEnum, CallSiteValue, IntValue, PointerValue,
};
use thir::{Shape, Shapes, Type, TypeId};

use crate::{CodegenError, Unit};

/// The bytes of a pointer, and of the widest number that one part of a value holds.
const WORD: u64 = 8;

/// The largest value that is not left in memory.
const DIRECT: u64 = 2 * WORD;

pub(crate) enum Passed<'c> {
    /// the value itself; without parts when it has no bytes
    Direct(Vec<Part<'c>>),
    /// where the value is
    Memory,
}

/// One word of a value, or what is left of the value after its last whole word.
#[derive(Clone, Copy)]
pub(crate) struct Part<'c> {
    r#type: BasicTypeEnum<'c>,
    offset: u64,
    align: u32,
}

/// Both sides of a call.
pub(crate) struct Signature<'c> {
    pub(crate) parameters: Vec<Passed<'c>>,
    pub(crate) result: Passed<'c>,
}

impl<'c> Passed<'c> {
    /// A reference that is one word.
    pub(crate) fn pointer(pointer: PointerType<'c>) -> Self {
        Self::Direct(vec![Part {
            r#type: pointer.into(),
            offset: 0,
            align: WORD as u32,
        }])
    }

    /// How many parameters of LLVM it is.
    pub(crate) fn count(&self) -> u32 {
        match self {
            Self::Direct(parts) => parts.len() as u32,
            Self::Memory => 1,
        }
    }

    fn types(&self, unit: &Unit<'c, '_>) -> Vec<BasicTypeEnum<'c>> {
        match self {
            Self::Direct(parts) => parts.iter().map(|part| part.r#type).collect(),
            Self::Memory => vec![unit.pointer().into()],
        }
    }
}

impl<'c> Unit<'c, '_> {
    pub(crate) fn passed(&self, r#type: TypeId) -> Result<Passed<'c>, CodegenError> {
        let layout = self.layout(r#type)?;
        if layout.size > DIRECT {
            return Ok(Passed::Memory);
        }
        let mut pointers = Vec::new();
        self.pointers(r#type, 0, &mut pointers)?;
        let parts = (0..layout.size).step_by(WORD as usize).map(|offset| {
            let bytes = (layout.size - offset).min(WORD);
            let r#type = match pointers.contains(&offset) {
                true => self.pointer().into(),
                false => self.bytes(bytes)?.into(),
            };
            Ok(Part {
                r#type,
                offset,
                align: layout.align.min(WORD) as u32,
            })
        });
        Ok(Passed::Direct(parts.collect::<Result<_, CodegenError>>()?))
    }

    /// The integer of `count` bytes, at most a word.
    fn bytes(&self, count: u64) -> Result<inkwell::types::IntType<'c>, CodegenError> {
        let bits = std::num::NonZeroU32::new(count as u32 * 8)
            .ok_or(CodegenError::NotSupported("a part without bytes"))?;
        self.context
            .custom_width_int_type(bits)
            .map_err(|error| CodegenError::Llvm(error.to_string()))
    }

    /// Notes where in a value of `r#type` that starts at `start` the pointers are: LLVM knows more about a
    /// pointer than about a number with its bits. An enum has a number there, as its variants may differ.
    fn pointers(
        &self,
        r#type: TypeId,
        start: u64,
        found: &mut Vec<u64>,
    ) -> Result<(), CodegenError> {
        let program = self.program.program;
        if program.pointee(r#type).is_some() {
            found.push(start);
            return Ok(());
        }
        match program.types().get(r#type) {
            Type::Reference { inner, .. } | Type::Pointer(inner) => {
                found.push(start);
                // an object: the second word is where its table is
                if matches!(program.types().get(*inner), Type::Dyn { .. }) {
                    found.push(start + WORD);
                }
            }
            // a slice, then its length
            Type::Array {
                kind: ArrayKind::NoLen | ArrayKind::RefSlice | ArrayKind::MutRefSlice,
                ..
            } => found.push(start),
            Type::Tuple(items) => {
                let items: Box<[_]> = items.iter().copied().collect();
                self.pointers_of_fields(r#type, &items, start, found)?;
            }
            Type::Named { def, arguments } => {
                let arguments: Box<[_]> = arguments.iter().copied().collect();
                match program.shape_of(*def, &arguments) {
                    Some(Shape::Struct(fields)) => {
                        self.pointers_of_fields(r#type, &fields, start, found)?;
                    }
                    Some(Shape::Distinct(inner)) => self.pointers(inner, start, found)?,
                    Some(Shape::Enum(_)) | None => {}
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn pointers_of_fields(
        &self,
        r#type: TypeId,
        fields: &[TypeId],
        start: u64,
        found: &mut Vec<u64>,
    ) -> Result<(), CodegenError> {
        let offsets = &self.layout(r#type)?.offsets;
        for (field, offset) in fields.iter().zip(offsets.iter()) {
            self.pointers(*field, start + offset, found)?;
        }
        Ok(())
    }

    pub(crate) fn signature(
        &self,
        parameters: impl IntoIterator<Item = TypeId>,
        result: TypeId,
    ) -> Result<Signature<'c>, CodegenError> {
        let parameters = parameters.into_iter().map(|r#type| self.passed(r#type));
        Ok(Signature {
            parameters: parameters.collect::<Result<_, _>>()?,
            result: self.passed(result)?,
        })
    }

    /// The type of a function: a result in memory comes first, as where it goes.
    pub(crate) fn function_type(&self, signature: &Signature<'c>) -> FunctionType<'c> {
        let result = match &signature.result {
            Passed::Memory => vec![self.pointer().into()],
            Passed::Direct(_) => Vec::new(),
        };
        let parameters = signature.parameters.iter().flat_map(|it| it.types(self));
        let types: Vec<BasicMetadataTypeEnum> = result
            .into_iter()
            .chain(parameters)
            .map(Into::into)
            .collect();
        match &signature.result {
            Passed::Direct(parts) if !parts.is_empty() => {
                self.returned_type(parts).fn_type(&types, false)
            }
            _ => self.context.bool_type().fn_type(&types, false),
        }
    }

    /// What a function returns with a result of `parts`: whether it is left for a panic, and then the parts.
    fn returned_type(&self, parts: &[Part<'c>]) -> StructType<'c> {
        let mut types = vec![self.context.bool_type().into()];
        types.extend(parts.iter().map(|part| part.r#type));
        self.context.struct_type(&types, false)
    }

    /// Reads the parts of the value at `from`.
    pub(crate) fn load(
        &self,
        from: PointerValue<'c>,
        parts: &[Part<'c>],
    ) -> Result<Vec<BasicValueEnum<'c>>, CodegenError> {
        let load = |part: &Part<'c>| {
            let from = self.part(&self.builder, from, part)?;
            let value = self.builder.build_load(part.r#type, from, "")?;
            aligned(value.as_instruction_value(), part)?;
            Ok(value)
        };
        parts.iter().map(load).collect()
    }

    /// Writes the parts of a value to `into`, with `builder`.
    pub(crate) fn store(
        &self,
        builder: &Builder<'c>,
        into: PointerValue<'c>,
        parts: &[Part<'c>],
        values: &[BasicValueEnum<'c>],
    ) -> Result<(), CodegenError> {
        for (part, value) in parts.iter().zip(values) {
            let into = self.part(builder, into, part)?;
            aligned(Some(builder.build_store(into, *value)?), part)?;
        }
        Ok(())
    }

    /// Where `part` of the value at `start` is.
    fn part(
        &self,
        builder: &Builder<'c>,
        start: PointerValue<'c>,
        part: &Part<'c>,
    ) -> Result<PointerValue<'c>, CodegenError> {
        if part.offset == 0 {
            return Ok(start);
        }
        let offset = self.context.i64_type().const_int(part.offset, false);
        // SAFETY: a part is within its value
        let moved = unsafe { builder.build_gep(self.context.i8_type(), start, &[offset], "")? };
        Ok(moved)
    }

    /// Returns from a function whose result, of the kind `result`, is at `from`. A panic leaves no result.
    pub(crate) fn leave(
        &self,
        result: &Passed<'c>,
        from: PointerValue<'c>,
        panicking: bool,
    ) -> Result<(), CodegenError> {
        let left = self.context.bool_type();
        let left = left.const_int(u64::from(panicking), false);
        let parts = match result {
            Passed::Direct(parts) if !parts.is_empty() => parts,
            _ => {
                self.builder.build_return(Some(&left))?;
                return Ok(());
            }
        };
        let mut returned = self.returned_type(parts).get_undef();
        let mut values = vec![left.into()];
        if !panicking {
            values.extend(self.load(from, parts)?);
        }
        for (index, value) in values.into_iter().enumerate() {
            let whole = self
                .builder
                .build_insert_value(returned, value, index as u32, "")?;
            returned = whole.into_struct_value();
        }
        self.builder.build_return(Some(&returned))?;
        Ok(())
    }

    /// Whether the function that was called is left for a panic.
    pub(crate) fn left(&self, call: CallSiteValue<'c>) -> Result<IntValue<'c>, CodegenError> {
        let returned = call
            .try_as_basic_value()
            .basic()
            .ok_or(CodegenError::NotSupported("a call without a result"))?;
        match returned {
            BasicValueEnum::StructValue(returned) => {
                let left = self.builder.build_extract_value(returned, 0, "")?;
                Ok(left.into_int_value())
            }
            left => Ok(left.into_int_value()),
        }
    }

    /// Writes what `call` returned to `into`, unless the function did that.
    pub(crate) fn keep(
        &self,
        call: CallSiteValue<'c>,
        result: &Passed<'c>,
        into: PointerValue<'c>,
    ) -> Result<(), CodegenError> {
        let returned = call.try_as_basic_value().basic();
        let (Passed::Direct(parts), Some(BasicValueEnum::StructValue(returned))) =
            (result, returned)
        else {
            return Ok(());
        };
        let values = (1..=parts.len() as u32)
            .map(|index| self.builder.build_extract_value(returned, index, ""))
            .collect::<Result<Vec<_>, _>>()?;
        self.store(&self.builder, into, parts, &values)
    }

    /// The arguments of LLVM for the value at `from`, which the function may write when it stays there.
    pub(crate) fn given(
        &self,
        from: PointerValue<'c>,
        passed: &Passed<'c>,
    ) -> Result<Vec<BasicMetadataValueEnum<'c>>, CodegenError> {
        Ok(match passed {
            Passed::Memory => vec![from.into()],
            Passed::Direct(parts) => {
                let values = self.load(from, parts)?;
                values.into_iter().map(Into::into).collect()
            }
        })
    }
}

/// Tells LLVM how `instruction` finds `part`: a value may be less aligned than the words it is passed in.
fn aligned(
    instruction: Option<inkwell::values::InstructionValue<'_>>,
    part: &Part<'_>,
) -> Result<(), CodegenError> {
    let Some(instruction) = instruction else {
        return Ok(());
    };
    instruction
        .set_alignment(part.align)
        .map_err(|error| CodegenError::Llvm(error.to_string()))
}
