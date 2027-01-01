//! What sol guarantees about a function and LLVM cannot see for itself.
//!
//! - `nounwind`: a panic is an ordinary return, and a function of C has nothing to unwind into.
//! - `noalias`: nothing else reaches the value of a `&mut` while it lives (GRAMMAR 5.31), nor the memory of a
//!   large argument or result, which the caller makes for one call.
//! - `readonly` and `noalias`: nobody writes the value of a `&` while it lives. A `Cell` is written through a
//!   `&`, so nothing of the kind is said of a `&` that reaches one.

use ast::{ArrayKind, Mutable};
use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::values::FunctionValue;
use mir::Body;
use thir::{Type, TypeId};

use crate::Unit;
use crate::passing::{Passed, Signature};

impl<'c> Unit<'c, '_> {
    fn attribute(&self, name: &str) -> Attribute {
        let kind = Attribute::get_named_enum_kind_id(name);
        self.context.create_enum_attribute(kind, 0)
    }

    pub(crate) fn never_unwinds(&self, function: FunctionValue<'c>) {
        function.add_attribute(AttributeLoc::Function, self.attribute("nounwind"));
    }

    /// Says what is known of `function`, which has the body `body` and the signature `signature`.
    pub(crate) fn describe(
        &self,
        function: FunctionValue<'c>,
        body: &Body,
        signature: &Signature<'c>,
    ) {
        self.never_unwinds(function);
        let mut index = 0;
        if matches!(signature.result, Passed::Memory) {
            self.describe_parameter(function, index, &["noalias"]);
            index += 1;
        }
        for (local, passed) in body.parameters().iter().zip(&signature.parameters) {
            // of a reference of two words, the first is where the value is
            let known = match passed {
                Passed::Memory => &["noalias"][..],
                Passed::Direct(_) => self.known_of(body.local(*local).r#type),
            };
            self.describe_parameter(function, index, known);
            index += passed.count();
        }
    }

    fn describe_parameter(&self, function: FunctionValue<'c>, index: u32, names: &[&str]) {
        for name in names {
            function.add_attribute(AttributeLoc::Param(index), self.attribute(name));
        }
    }

    /// Only a parameter that is a reference itself: one in a struct may end before the function does.
    fn known_of(&self, r#type: TypeId) -> &'static [&'static str] {
        match self.program.program.types().get(r#type) {
            Type::Reference {
                mutable: Mutable::Mut,
                ..
            }
            | Type::Array {
                kind: ArrayKind::MutRefSlice,
                ..
            } => &["noalias"],
            Type::Reference { inner, .. }
            | Type::Array {
                kind: ArrayKind::RefSlice,
                element: inner,
            } if !self.program.program.holds_cell(*inner) => &["noalias", "readonly"],
            _ => &[],
        }
    }
}
