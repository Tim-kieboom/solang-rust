//! `.copy` of a value that owns something (GRAMMAR 5.6): the body of `copyValue` of `std` for one type, which
//! copies part by part.

use std::collections::HashSet;

use ast::{ArrayKind, Mutable};
use mir::{Body, Callee, FunctionRef, Operand, Place, Rvalue, TerminatorKind};
use thir::{Type, TypeId};
use utils::collections::{array::Arr, shared_str::SharedStrFactory};
use vocab::{Ident, InternalType, Literal};

use crate::{
    Builder,
    derived::{Writing, behind, field_of, part_of},
    drops::Parts,
};

impl Builder<'_> {
    /// The body of `copyValue` for the type it is asked for. `None` for any other function.
    pub(crate) fn copied(&mut self, index: usize, function: &FunctionRef) -> Option<Body> {
        if function.default.is_some()
            || function.callee != Callee::Named
            || Some(function.function) != self.copy_value
        {
            return None;
        }
        let &this = function.generics.first()?;
        let receiver = self.reference(this);
        let span = self.instances[index].span;
        let mut at = Writing::new(this, span);
        let value = at.parameter(receiver);
        // what owns nothing is its bytes
        if !self.needs_drop(index, this, &mut HashSet::new()) {
            at.assign(at.result(), Rvalue::Use(Operand::Copy(behind(&value))));
        } else if self.is_text(index, this) {
            let target = call_of(self.copy_str?, &[]);
            at.call(target, vec![Operand::Copy(value)]);
        } else if let Some(element) = self.listed(this) {
            let target = call_of(self.copy_items?, &[element]);
            at.call(target, vec![Operand::Copy(value)]);
        } else {
            self.copy_parts(index, &mut at, this, &value)?;
        }
        at.terminate(TerminatorKind::Goto(at.exit));
        Some(at.body)
    }

    /// The element of the `[dyn]T` that `r#type` is.
    fn listed(&self, r#type: TypeId) -> Option<TypeId> {
        match self.program.types.get(r#type) {
            Type::Array {
                kind: ArrayKind::Dynamic,
                element,
            } => Some(*element),
            Type::Named { def, arguments } if Some(*def) == self.program.types.dyn_array() => {
                arguments.iter().next().copied()
            }
            _ => None,
        }
    }

    /// Whether `r#type` is `str`: what `copyStr` returns.
    fn is_text(&mut self, index: usize, r#type: TypeId) -> bool {
        self.copy_str
            .and_then(|function| self.signature_of(index, function, &[]))
            .is_some_and(|signature| signature.return_type == r#type)
    }

    /// The fields of a struct or tuple, those of the variant an enum is, or the base of a `distinct` type.
    fn copy_parts(
        &mut self,
        index: usize,
        at: &mut Writing,
        this: TypeId,
        value: &Place,
    ) -> Option<()> {
        match self.parts_of(index, this) {
            Parts::Struct(parts) => {
                let places = (0..parts.len()).map(|field| part_of(value, field, at.span));
                let copies = self.copy_each(at, places.zip(parts.iter().copied()).collect())?;
                let built = match *self.program.types.get(this) {
                    Type::Named { def, .. } => Rvalue::Aggregate {
                        r#struct: def,
                        fields: copies,
                    },
                    _ => Rvalue::Tuple(copies),
                };
                at.assign(at.result(), built);
            }
            Parts::Enum(variants) => {
                let u32 = self
                    .program
                    .types
                    .intern(Type::Primitive(InternalType::U32));
                let names = self.names_of_variants(this)?;
                let tag = at.local(u32);
                at.assign(tag.clone(), Rvalue::Tag(behind(value)));
                for (variant, (parts, (name, _))) in variants.iter().zip(&names).enumerate() {
                    let next = at.body.alloc_block();
                    at.expect(tag.clone(), u32, Literal::Uint(variant as u128), next);
                    let places =
                        (0..parts.len()).map(|field| field_of(value, variant, field, at.span));
                    let copies = self.copy_each(at, places.zip(parts.iter().copied()).collect())?;
                    let built = Rvalue::Variant {
                        variant,
                        name: Ident::new(&mut SharedStrFactory::default(), name, at.span),
                        fields: copies,
                    };
                    at.assign(at.result(), built);
                    at.terminate(TerminatorKind::Goto(at.exit));
                    at.block = next;
                }
                // there is no other tag
            }
            Parts::Distinct(base) => {
                let copies = self.copy_each(at, vec![(behind(value), base)])?;
                let cast = Rvalue::Cast {
                    operand: copies.iter().next()?.clone(),
                    r#type: this,
                };
                at.assign(at.result(), cast);
            }
            Parts::None => return None,
        }
        Some(())
    }

    /// Calls `copyValue` for what is at each place, and gives the copies.
    fn copy_each(&mut self, at: &mut Writing, parts: Vec<(Place, TypeId)>) -> Option<Arr<Operand>> {
        let copy = self.copy_value?;
        let mut copies = Vec::with_capacity(parts.len());
        for (place, r#type) in parts {
            let reference = self.reference(r#type);
            let (borrowed, copied) = (at.local(reference), at.local(r#type));
            let value = Rvalue::Reference {
                mutable: Mutable::Immut,
                place,
            };
            at.assign(borrowed.clone(), value);
            at.call_into(
                copied.clone(),
                call_of(copy, &[r#type]),
                vec![Operand::Copy(borrowed)],
            );
            copies.push(Operand::Move(copied));
        }
        Some(Arr::from_vec(copies))
    }
}

fn call_of(function: collect::DefId, generics: &[TypeId]) -> FunctionRef {
    FunctionRef {
        function,
        generics: generics.into(),
        default: None,
        callee: Default::default(),
    }
}
