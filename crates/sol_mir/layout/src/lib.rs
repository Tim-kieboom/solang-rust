//! The layout of a type on a [`Target`]: its size, its alignment and where its fields are. The interpreter and
//! LLVM both read it, so they agree on the bytes (pipeline plan, "Layout is a stage with a `Target`").

mod fault;
mod program;
#[cfg(test)]
mod tests;
pub mod visualize;

pub use fault::{LayoutFault, LayoutFaultKind, LayoutFaultTag};
pub use program::{CrateLayouts, lay_out_crate, lay_out_types};

use std::{cmp::Reverse, collections::HashMap};

use ast::{ArrayKind, Mutable};
use collect::DefId;
use thir::{Shape, Shapes, Thir, Type, TypeId, TypeTable};
use utils::collections::array::Arr;
use vocab::{InternalType, PointerWidth, Target};

/// The bytes a value takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub size: u64,
    /// a power of two; the size is a multiple of it
    pub align: u64,
    /// where each field of a tuple or struct starts, in the order the fields are written
    pub offsets: Arr<u64>,
    /// the bytes of the number at the start of an enum that says which variant it is: none with one variant
    pub tag: u64,
    /// where each field of each variant of an enum starts
    pub variants: Arr<Arr<u64>>,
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
    /// a struct or `distinct` type holds itself by value: the first of those that hold each other
    InfiniteSize(DefId),
}

/// The layout of `r#type`, a type of `types`, on `target`. `items` says what the named types hold.
pub fn layout_of(
    items: &Thir,
    types: &TypeTable,
    target: Target,
    r#type: TypeId,
) -> Result<Layout, LayoutError> {
    let mut layouts = Layouts::new(items, types, target);
    let layout = layouts.of(r#type);
    layouts.addressable(layout)
}

/// A named type: its definition and type arguments.
type Nominal = (DefId, Box<[TypeId]>);

struct Layouts<'a> {
    shapes: &'a dyn Shapes,
    types: &'a TypeTable,
    target: Target,
    /// the named types laid out so far: one that is used often is worked out once
    done: HashMap<Nominal, Layout>,
    /// the named types being laid out, each held by value by the one before it
    open: Vec<Nominal>,
}

impl<'a> Layouts<'a> {
    fn new(shapes: &'a dyn Shapes, types: &'a TypeTable, target: Target) -> Self {
        Self {
            shapes,
            types,
            target,
            done: HashMap::new(),
            open: Vec::new(),
        }
    }

    /// `layout`, unless it is more than the target can address.
    fn addressable(&self, layout: Result<Layout, LayoutError>) -> Result<Layout, LayoutError> {
        match layout {
            Ok(layout) if layout.size > largest(self.target) => Err(LayoutError::TooLarge),
            other => other,
        }
    }

    fn of(&mut self, r#type: TypeId) -> Result<Layout, LayoutError> {
        match self.types.get(r#type) {
            Type::Primitive(primitive)
            | Type::Limited {
                base: primitive, ..
            } => Ok(self.primitive(*primitive)),
            Type::Reference { mutable, inner } => self.reference_to(*mutable, *inner),
            Type::Pointer(inner) => Ok(self.pointer_to(*inner)),
            Type::Tuple(items) => self.aggregate(items),
            Type::Array { kind, element } => self.array(*kind, *element),
            Type::Named { def, arguments } => {
                self.named(*def, &arguments.iter().copied().collect::<Box<[_]>>())
            }
            Type::Dyn { .. } => Err(LayoutError::Unsized),
            // a parameter has no layout until it is replaced by an argument
            Type::Opaque { .. }
            | Type::Parameter { .. }
            | Type::Associated { .. }
            | Type::Counted { .. }
            | Type::Length(_)
            | Type::Error => Err(LayoutError::Unsupported),
        }
    }

    /// The layout of a struct or a `distinct` type.
    fn named(&mut self, def: DefId, arguments: &[TypeId]) -> Result<Layout, LayoutError> {
        let nominal: Nominal = (def, arguments.into());
        if let Some(layout) = self.done.get(&nominal) {
            return Ok(layout.clone());
        }
        if let Some(start) = self.open.iter().position(|open| *open == nominal) {
            // one name for the whole cycle, wherever it was entered
            let first = self.open[start..].iter().map(|(def, _)| *def).min();
            return Err(LayoutError::InfiniteSize(first.unwrap_or(def)));
        }

        self.open.push(nominal.clone());
        let layout = match self.shapes.shape_of(def, arguments) {
            Some(Shape::Struct(fields)) => self.aggregate(&fields),
            Some(Shape::Distinct(inner)) => self.of(inner),
            Some(Shape::Enum(variants)) => self.enumeration(&variants, self.shapes.tag_of(def)),
            None => Err(LayoutError::Unsupported),
        };
        self.open.pop();
        if let Ok(layout) = &layout {
            self.done.insert(nominal, layout.clone());
        }
        layout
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

    /// A reference is a pointer, except for a `&` to a `distinct []T`: that one is short for a reference to
    /// what it owns, a slice (`&str` is `&str..`, GRAMMAR 3.3). A `&mut` to one refers to the owner, which it
    /// can give a new value (O188).
    fn reference_to(&self, mutable: Mutable, pointee: TypeId) -> Result<Layout, LayoutError> {
        if mutable.is_mut() {
            return Ok(self.pointer_to(pointee));
        }
        let Type::Named { def, arguments } = self.types.get(pointee) else {
            return Ok(self.pointer_to(pointee));
        };
        let arguments: Box<[_]> = arguments.iter().copied().collect();
        match self.shapes.shape_of(*def, &arguments) {
            Some(Shape::Struct(_) | Shape::Enum(_)) => Ok(self.words(1)),
            Some(Shape::Distinct(target)) => match self.types.get(target) {
                Type::Array {
                    kind: ArrayKind::NoLen,
                    ..
                } => Ok(self.words(2)),
                // a `distinct` of a `distinct`: it is open whether that owns a slice (TODO.md)
                Type::Named {
                    def: inner,
                    arguments,
                } if !matches!(
                    self.shapes
                        .shape_of(*inner, &arguments.iter().copied().collect::<Box<[_]>>()),
                    Some(Shape::Struct(_) | Shape::Enum(_))
                ) =>
                {
                    Err(LayoutError::Unsupported)
                }
                _ => Ok(self.pointer_to(target)),
            },
            // what the type is decides how wide the reference is
            None => Err(LayoutError::Unsupported),
        }
    }

    /// A pointer to `[..]T` carries the length too.
    fn pointer_to(&self, pointee: TypeId) -> Layout {
        match self.types.get(pointee) {
            // an object is where the value is and which table its methods are in
            Type::Array {
                kind: ArrayKind::Unsized,
                ..
            }
            | Type::Dyn { .. } => self.words(2),
            _ => self.words(1),
        }
    }

    fn array(&mut self, kind: ArrayKind, element: TypeId) -> Result<Layout, LayoutError> {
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
            ArrayKind::Inferred | ArrayKind::Computed(_) => Err(LayoutError::Unsupported),
        }
    }

    /// Fields one after the other, the largest alignment first and otherwise as written, so that there is
    /// padding only at the end.
    fn aggregate(&mut self, fields: &[TypeId]) -> Result<Layout, LayoutError> {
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
            ..Layout::scalar(0, 1)
        })
    }

    /// The tag and then, for each variant, its fields, the smallest alignment first so that they fill the
    /// bytes after the tag. The variants share those bytes.
    fn enumeration(
        &mut self,
        variants: &[Box<[TypeId]>],
        written: Option<u64>,
    ) -> Result<Layout, LayoutError> {
        let tag = written.unwrap_or(match variants.len() {
            0 | 1 => 0,
            2..=0x100 => 1,
            0x101..=0x1_0000 => 2,
            _ => 4,
        });
        let mut align = tag.max(1);
        let mut end = tag;
        let mut all = Vec::with_capacity(variants.len());
        for variant in variants {
            let fields = variant
                .iter()
                .map(|field| self.of(*field))
                .collect::<Result<Vec<_>, _>>()?;
            let mut order: Vec<usize> = (0..fields.len()).collect();
            order.sort_by_key(|&field| fields[field].align);

            let mut offsets = vec![0; fields.len()];
            let mut offset = tag;
            for field in order {
                offset = offset
                    .checked_next_multiple_of(fields[field].align)
                    .ok_or(LayoutError::TooLarge)?;
                offsets[field] = offset;
                offset = offset
                    .checked_add(fields[field].size)
                    .ok_or(LayoutError::TooLarge)?;
                align = align.max(fields[field].align);
            }
            end = end.max(offset);
            all.push(Arr::from_vec(offsets));
        }
        Ok(Layout {
            size: end
                .checked_next_multiple_of(align)
                .ok_or(LayoutError::TooLarge)?,
            align,
            variants: Arr::from_vec(all),
            tag,
            ..Layout::scalar(0, 1)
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
            tag: 0,
            variants: Arr::from_vec(Vec::new()),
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
