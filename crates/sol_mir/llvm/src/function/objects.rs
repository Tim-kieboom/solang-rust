//! Trait objects: making one, and calling a method through its table.

use inkwell::values::PointerValue;
use mir::{FunctionRef, Operand, Unwind};
use thir::{Type, TypeId};

use super::Writer;
use crate::CodegenError;
use crate::passing::Passed;

impl<'c> Writer<'_, 'c, '_> {
    /// `into` = `operand`, a reference to a `from`, as the object of the type `r#type`.
    pub(super) fn unsize(
        &mut self,
        into: PointerValue<'c>,
        operand: &Operand,
        from: TypeId,
        r#type: TypeId,
    ) -> Result<(), CodegenError> {
        let address = self.address(operand)?;
        // one that is upcast keeps its table
        if matches!(self.type_of(from), Type::Dyn { .. }) {
            return self.copy(into, address, 16);
        }
        let object = match self.type_of(r#type) {
            Type::Reference { inner, .. } => Some(*inner),
            _ => None,
        };
        let table = object
            .and_then(|object| self.unit.program.program.vtable_of(from, object))
            .ok_or(CodegenError::NotSupported("an object without a table"))?;
        self.copy(into, address, 8)?;
        let table = self.unit.table(table)?;
        let second = self.offset(into, 8)?;
        self.unit.builder.build_store(second, table)?;
        Ok(())
    }

    /// Calls what the table of the object that `this` is says for the method. It gets where the value is.
    pub(super) fn virtual_call(
        &mut self,
        function: &FunctionRef,
        arguments: &[Operand],
        into: PointerValue<'c>,
        result: TypeId,
        unwind: Unwind,
    ) -> Result<(), CodegenError> {
        let Some((object, others)) = arguments.split_first() else {
            return Err(CodegenError::NotSupported("a method of no object"));
        };
        let pointer = self.unit.pointer();
        let from = self.address(object)?;
        let this = self.unit.builder.build_load(pointer, from, "this")?;
        let second = self.offset(from, 8)?;
        let table = self.unit.builder.build_load(pointer, second, "")?;

        // the method has a reference to its value where the call has one to the object
        let mut types = Vec::new();
        for argument in others {
            types.push(self.operand_type(argument)?);
        }
        let mut signature = self.unit.signature(types, result)?;
        let (mut values, returned) = self.returned(&signature, result)?;
        values.push(this.into());
        for (argument, passed) in others.iter().zip(&signature.parameters) {
            values.extend(self.argument(argument, passed)?);
        }
        signature
            .parameters
            .insert(0, Passed::pointer(self.unit.pointer()));

        self.unit.called.insert(function.function);
        let slot = self.unit.slot(function.function)?;
        let entry = self.offset(table.into_pointer_value(), u64::from(slot) * 8)?;
        let method = self.unit.builder.build_load(pointer, entry, "")?;
        let r#type = self.unit.function_type(&signature);
        let call = self.unit.builder.build_indirect_call(
            r#type,
            method.into_pointer_value(),
            &values,
            "",
        )?;
        self.check(call, unwind)?;
        let size = self.layout(result)?.size;
        self.finish_call(call, &signature, returned, into, size)
    }
}
