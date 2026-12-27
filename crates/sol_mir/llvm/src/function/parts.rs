//! Values with parts: structs, enums, references and text, each part at its offset in the layout.

use ast::ArrayKind;
use inkwell::IntPredicate;
use inkwell::values::PointerValue;
use mir::{Operand, Place, Projection, SwitchCase};
use thir::{Shape, Shapes, Type, TypeId};
use vocab::{InternalType, Literal};

use super::Writer;
use crate::CodegenError;

impl<'c> Writer<'_, 'c, '_> {
    /// Where `place` is, and its type.
    pub(super) fn place(
        &mut self,
        place: &Place,
    ) -> Result<(PointerValue<'c>, TypeId), CodegenError> {
        let mut address = *self
            .locals
            .get(&place.local)
            .ok_or(CodegenError::NotSupported("a local that is not there"))?;
        let mut r#type = self.body.local(place.local).r#type;
        for projection in &place.projections {
            let (offset, inner) = match projection {
                Projection::Field { index, .. } => self.field(r#type, *index)?,
                Projection::Variant { variant, index, .. } => {
                    self.variant_field(r#type, *variant, *index)?
                }
                Projection::Dereference => {
                    (address, r#type) = self.dereference(address, r#type)?;
                    continue;
                }
            };
            address = self.offset(address, offset)?;
            r#type = inner;
        }
        Ok((address, r#type))
    }

    /// Where the field of a struct starts, and its type.
    fn field(&self, r#type: TypeId, index: usize) -> Result<(u64, TypeId), CodegenError> {
        let Some(Shape::Struct(fields)) = self.shape(r#type) else {
            return Err(CodegenError::NotSupported("a field of this value"));
        };
        let offset = self.layout(r#type)?.offsets.get(index);
        match (offset, fields.get(index)) {
            (Some(&offset), Some(&field)) => Ok((offset, field)),
            _ => Err(CodegenError::NotSupported("a field that is not there")),
        }
    }

    /// Where a field of a variant of an enum starts, and its type.
    fn variant_field(
        &self,
        r#type: TypeId,
        variant: usize,
        index: usize,
    ) -> Result<(u64, TypeId), CodegenError> {
        let Some(Shape::Enum(variants)) = self.shape(r#type) else {
            return Err(CodegenError::NotSupported("a variant of this value"));
        };
        let offsets = self.layout(r#type)?.variants.get(variant);
        let offset = offsets.and_then(|offsets| offsets.get(index));
        let field = variants.get(variant).and_then(|fields| fields.get(index));
        match (offset, field) {
            (Some(&offset), Some(&field)) => Ok((offset, field)),
            _ => Err(CodegenError::NotSupported("a field that is not there")),
        }
    }

    /// What the pointer of the type `r#type` at `address` points at.
    fn dereference(
        &mut self,
        address: PointerValue<'c>,
        r#type: TypeId,
    ) -> Result<(PointerValue<'c>, TypeId), CodegenError> {
        let program = self.unit.program.program;
        let inner = match self.type_of(r#type) {
            Type::Reference { inner, .. } | Type::Pointer(inner) => *inner,
            _ => program
                .pointee(r#type)
                .ok_or(CodegenError::NotSupported("dereferencing this value"))?,
        };
        // a wider pointer has a length too, which is not read yet
        if self.layout(r#type)?.size != 8 {
            return Err(CodegenError::NotSupported("dereferencing a slice"));
        }
        let pointer = self.unit.pointer();
        let target = self.unit.builder.build_load(pointer, address, "")?;
        Ok((target.into_pointer_value(), inner))
    }

    /// What the named type `r#type` holds.
    fn shape(&self, r#type: TypeId) -> Option<Shape> {
        let Type::Named { def, arguments } = self.type_of(r#type) else {
            return None;
        };
        let arguments: Box<[_]> = arguments.iter().copied().collect();
        self.unit.program.program.shape_of(*def, &arguments)
    }

    /// `into = &place`, where `into` is a reference of `size` bytes.
    pub(super) fn reference(
        &mut self,
        into: PointerValue<'c>,
        place: &Place,
        size: u64,
    ) -> Result<(), CodegenError> {
        if size == 8 {
            let (address, _) = self.place(place)?;
            self.unit.builder.build_store(into, address)?;
            return Ok(());
        }
        // a wide reference borrowed again, as in `&*text`, is the reference itself
        if let Some((Projection::Dereference, pointer)) = place.projections.split_last() {
            let (from, pointer) = self.place(&Place {
                local: place.local,
                projections: pointer.to_vec(),
            })?;
            if self.layout(pointer)?.size == size {
                return self.copy(into, from, size);
            }
        }
        // `&owned` of a `[]T` or of text refers to the elements: the reference is what the owner holds
        let (owner, r#type) = self.place(place)?;
        if self.owns_elements(r#type) && self.layout(r#type)?.size == size {
            return self.copy(into, owner, size);
        }
        Err(CodegenError::NotSupported("a reference to a slice"))
    }

    /// Whether `r#type` is `[]T` or `distinct` over one.
    fn owns_elements(&self, r#type: TypeId) -> bool {
        match self.type_of(r#type) {
            Type::Array { kind, .. } => *kind == ArrayKind::NoLen,
            _ => matches!(
                self.shape(r#type),
                Some(Shape::Distinct(inner)) if self.owns_elements(inner)
            ),
        }
    }

    /// A struct or a variant of an enum, of the type `r#type`: `parts` are what goes where. It is made
    /// beside `into` and then moved there, as a part may be read from what is written.
    pub(super) fn assemble(
        &mut self,
        into: PointerValue<'c>,
        r#type: TypeId,
        variant: Option<usize>,
        parts: &[Operand],
    ) -> Result<(), CodegenError> {
        let layout = self.layout(r#type)?;
        let (size, tag) = (layout.size, layout.tag);
        let offsets = match variant {
            Some(variant) => layout.variants.get(variant),
            None => Some(&layout.offsets),
        };
        let offsets: Vec<u64> = offsets
            .ok_or(CodegenError::NotSupported("a variant that is not there"))?
            .iter()
            .copied()
            .collect();
        let made = self.memory_of(r#type)?;
        if let Some(variant) = variant
            && tag > 0
        {
            let number = self.tag_type(tag)?.const_int(variant as u64, false);
            self.unit.builder.build_store(made, number)?;
        }
        for (part, offset) in parts.iter().zip(offsets) {
            let of = self.operand_type(part)?;
            let length = self.layout(of)?.size;
            let from = self.address(part)?;
            let at = self.offset(made, offset)?;
            self.copy(at, from, length)?;
        }
        self.copy(into, made, size)
    }

    /// `into` = which variant the enum in `place` is, as a `u32`.
    pub(super) fn tag(
        &mut self,
        into: PointerValue<'c>,
        place: &Place,
    ) -> Result<(), CodegenError> {
        let (address, r#type) = self.place(place)?;
        let tag = self.layout(r#type)?.tag;
        let i32 = self.unit.context.i32_type();
        // without a tag there is one variant, the first
        let number = if tag == 0 {
            i32.const_zero()
        } else {
            let narrow = self.tag_type(tag)?;
            let read = self.unit.builder.build_load(narrow, address, "")?;
            self.unit
                .builder
                .build_int_cast_sign_flag(read.into_int_value(), i32, false, "")?
        };
        self.unit.builder.build_store(into, number)?;
        Ok(())
    }

    fn tag_type(&self, bytes: u64) -> Result<inkwell::types::IntType<'c>, CodegenError> {
        let context = self.unit.context;
        match bytes {
            1 => Ok(context.i8_type()),
            2 => Ok(context.i16_type()),
            4 => Ok(context.i32_type()),
            _ => Err(CodegenError::NotSupported("a tag of this size")),
        }
    }

    /// Whether `r#type` is `&str`: a reference to a `distinct []u8`.
    pub(super) fn is_text(&self, r#type: TypeId) -> bool {
        let Type::Reference { inner, .. } = self.type_of(r#type) else {
            return false;
        };
        let Some(Shape::Distinct(held)) = self.shape(*inner) else {
            return false;
        };
        let Type::Array {
            kind: ArrayKind::NoLen,
            element,
        } = self.type_of(held)
        else {
            return false;
        };
        matches!(self.type_of(*element), Type::Primitive(InternalType::U8))
    }

    /// A `match` on the `&str` `value`: the cases are tried in order, the length before the bytes.
    pub(super) fn switch_text(
        &mut self,
        value: &Operand,
        cases: &[SwitchCase],
        otherwise: mir::BlockId,
    ) -> Result<(), CodegenError> {
        let context = self.unit.context;
        let (i32, i64) = (context.i32_type(), context.i64_type());
        let pointer = self.unit.pointer();
        let from = self.address(value)?;
        let bytes = self.unit.builder.build_load(pointer, from, "")?;
        let second = self.offset(from, 8)?;
        let length = self.unit.builder.build_load(i64, second, "")?;
        let length = length.into_int_value();
        for case in cases {
            let Literal::String(literal) = &case.value else {
                return Err(CodegenError::NotSupported("this case of a text"));
            };
            let target = self.target(case.target)?;
            let next = context.append_basic_block(self.function, "");
            let count = i64.const_int(literal.str.len() as u64, false);
            let same = self
                .unit
                .builder
                .build_int_compare(IntPredicate::EQ, length, count, "")?;
            if literal.str.is_empty() {
                self.unit
                    .builder
                    .build_conditional_branch(same, target, next)?;
            } else {
                let compared = context.append_basic_block(self.function, "");
                self.unit
                    .builder
                    .build_conditional_branch(same, compared, next)?;
                self.unit.builder.position_at_end(compared);
                let memcmp = self.unit.external(
                    "memcmp",
                    &[pointer.into(), pointer.into(), i64.into()],
                    Some(i32),
                )?;
                let text = self.unit.text(&literal.str)?;
                let arguments = [bytes.into(), text.into(), count.into()];
                let call = self.unit.builder.build_call(memcmp, &arguments, "")?;
                let Some(difference) = call.try_as_basic_value().basic() else {
                    return Err(CodegenError::Llvm("a `memcmp` that gives nothing".into()));
                };
                let equal = self.unit.builder.build_int_compare(
                    IntPredicate::EQ,
                    difference.into_int_value(),
                    i32.const_zero(),
                    "",
                )?;
                self.unit
                    .builder
                    .build_conditional_branch(equal, target, next)?;
            }
            self.unit.builder.position_at_end(next);
        }
        let otherwise = self.target(otherwise)?;
        self.unit.builder.build_unconditional_branch(otherwise)?;
        Ok(())
    }
}
