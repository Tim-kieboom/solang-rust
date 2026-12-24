//! The layout of a type on a [`Target`]: its size, its alignment and where its fields are. The interpreter and
//! LLVM both read it, so they agree on the bytes (pipeline plan, "Layout is a stage with a `Target`").

#[cfg(test)]
mod tests;

use std::cmp::Reverse;

use ast::ArrayKind;
use thir::{Type, TypeId, TypeTable};
use utils::collections::array::Arr;
use vocab::{InternalType, PointerWidth, Target};

/// The bytes a value takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub size: u64,
    /// a power of two; the size is a multiple of it
    pub align: u64,
    /// where each field of a tuple starts, in the order the fields are written
    pub offsets: Arr<u64>,
}

/// Why a type has no layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutError {
    /// `[..]T`: only known at runtime, it lives behind a reference or pointer
    Unsized,
    /// more bytes than the target can address
    TooLarge,
    /// a type whose layout is not built yet, or a wrong one
    Unsupported,
}

/// The layout of `r#type`, a type of `types`, on `target`.
pub fn layout_of(types: &TypeTable, target: Target, r#type: TypeId) -> Result<Layout, LayoutError> {
    let layout = Layouts { types, target }.of(r#type)?;
    if layout.size > largest(target) {
        return Err(LayoutError::TooLarge);
    }
    Ok(layout)
}

struct Layouts<'a> {
    types: &'a TypeTable,
    target: Target,
}

impl Layouts<'_> {
    fn of(&self, r#type: TypeId) -> Result<Layout, LayoutError> {
        match self.types.get(r#type) {
            Type::Primitive(primitive) => Ok(self.primitive(*primitive)),
            Type::Reference { inner, .. } | Type::Pointer(inner) => Ok(self.pointer_to(*inner)),
            Type::Tuple(items) => self.aggregate(items),
            Type::Array { kind, element } => self.array(*kind, *element),
            Type::Named(_) | Type::Error => Err(LayoutError::Unsupported),
        }
    }

    fn primitive(&self, primitive: InternalType) -> Layout {
        use InternalType::*;
        let size = match self.target.fixed_width(primitive) {
            None | Never => 0,
            Bool | U8 | I8 => 1,
            U16 | I16 => 2,
            U32 | I32 | F32 | Char => 4,
            U64 | I64 | F64 => 8,
            U128 | I128 => 16,
            Uint | Int => self.word(),
        };
        Layout::scalar(size, size.max(1))
    }

    fn word(&self) -> u64 {
        match self.target.pointer_width {
            PointerWidth::Bits32 => 4,
            PointerWidth::Bits64 => 8,
        }
    }

    /// `words` words, as a pointer with what it needs to know about the pointee.
    fn words(&self, words: u64) -> Layout {
        Layout::scalar(words * self.word(), self.word())
    }

    /// A pointer to `[..]T` carries the length too.
    fn pointer_to(&self, pointee: TypeId) -> Layout {
        match self.types.get(pointee) {
            Type::Array {
                kind: ArrayKind::Unsized,
                ..
            } => self.words(2),
            _ => self.words(1),
        }
    }

    fn array(&self, kind: ArrayKind, element: TypeId) -> Result<Layout, LayoutError> {
        match kind {
            ArrayKind::Fixed(length) => {
                let element = self.of(element)?;
                // the size of a type is a multiple of its alignment, so it is the distance between elements
                let size = element
                    .size
                    .checked_mul(length)
                    .ok_or(LayoutError::TooLarge)?;
                Ok(Layout::scalar(size, element.align))
            }
            // a pointer and a length
            ArrayKind::NoLen | ArrayKind::RefSlice | ArrayKind::MutRefSlice => Ok(self.words(2)),
            // a pointer, a length and a capacity
            ArrayKind::Dynamic => Ok(self.words(3)),
            ArrayKind::Unsized => Err(LayoutError::Unsized),
            ArrayKind::Inferred => Err(LayoutError::Unsupported),
        }
    }

    /// Fields one after the other, the largest alignment first and otherwise as written, so that there is
    /// padding only at the end.
    fn aggregate(&self, fields: &[TypeId]) -> Result<Layout, LayoutError> {
        let fields = fields
            .iter()
            .map(|field| self.of(*field))
            .collect::<Result<Vec<_>, _>>()?;
        let mut order: Vec<usize> = (0..fields.len()).collect();
        order.sort_by_key(|&field| Reverse(fields[field].align));

        let mut offsets = vec![0; fields.len()];
        let mut end: u64 = 0;
        for field in order {
            offsets[field] = end;
            end = end
                .checked_add(fields[field].size)
                .ok_or(LayoutError::TooLarge)?;
        }
        let align = fields.iter().map(|field| field.align).max().unwrap_or(1);
        Ok(Layout {
            size: end
                .checked_next_multiple_of(align)
                .ok_or(LayoutError::TooLarge)?,
            align,
            offsets: Arr::from_vec(offsets),
        })
    }
}

impl Layout {
    /// A value without fields.
    fn scalar(size: u64, align: u64) -> Self {
        Self {
            size,
            align,
            offsets: Arr::from_vec(Vec::new()),
        }
    }
}

/// The largest size of a value: what a signed offset of the target reaches.
fn largest(target: Target) -> u64 {
    match target.pointer_width {
        PointerWidth::Bits32 => u64::from(i32::MAX.unsigned_abs()),
        PointerWidth::Bits64 => i64::MAX.unsigned_abs(),
    }
}
