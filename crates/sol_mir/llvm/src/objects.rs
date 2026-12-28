//! The tables of trait objects. An object is the address of its value and then the address of its table. Every
//! table is an array with a slot for each method of any table, so that a method has the same slot in all of
//! them, also in the table of an object that was upcast.
//!
//! Only what can run is compiled: a slot is filled when a compiled function calls its method through an object,
//! and only in the tables that a compiled function makes an object with.

use inkwell::module::Linkage;
use inkwell::types::ArrayType;
use inkwell::values::{GlobalValue, PointerValue};

use collect::DefId;

use crate::{CodegenError, Unit, names};

impl<'c> Unit<'c, '_> {
    /// The slot of `method` in every table.
    pub(crate) fn slot(&self, method: DefId) -> Result<u32, CodegenError> {
        self.slots
            .iter()
            .position(|slot| *slot == method)
            .and_then(|slot| u32::try_from(slot).ok())
            .ok_or(CodegenError::NotSupported("a method that no object has"))
    }

    fn table_type(&self) -> Result<ArrayType<'c>, CodegenError> {
        let slots = u32::try_from(self.slots.len())
            .map_err(|_| CodegenError::NotSupported("this many methods"))?;
        Ok(self.pointer().array_type(slots))
    }

    /// Where the table `index` of the program is; its slots are filled at the end.
    pub(crate) fn table(&mut self, index: usize) -> Result<PointerValue<'c>, CodegenError> {
        if let Some(table) = self.tables.get(&index) {
            return Ok(table.as_pointer_value());
        }
        let r#type = self.table_type()?;
        let program = self.program.program;
        let made = program
            .vtables()
            .get(index)
            .ok_or(CodegenError::NotSupported("a table that is not there"))?;
        let name = names::table(self.program.crates, program.types(), made);
        let table: GlobalValue<'c> = self.module.add_global(r#type, None, &name);
        table.set_constant(true);
        table.set_linkage(Linkage::Private);
        self.tables.insert(index, table);
        Ok(table.as_pointer_value())
    }

    /// Declares what the tables need by now. Whether that left a function without its body.
    pub(crate) fn fill_tables(&mut self) -> Result<bool, CodegenError> {
        let program = self.program.program;
        let made: Vec<usize> = self.tables.keys().copied().collect();
        for index in made {
            let Some(table) = program.vtables().get(index) else {
                return Err(CodegenError::NotSupported("a table that is not there"));
            };
            for (method, run) in &table.methods {
                if self.called.contains(method) {
                    self.function(run)?;
                }
            }
        }
        Ok(!self.pending.is_empty())
    }

    /// Writes the slots of every table that was made.
    pub(crate) fn write_tables(&mut self) -> Result<(), CodegenError> {
        let program = self.program.program;
        let pointer = self.pointer();
        for (&index, global) in &self.tables {
            let mut slots = vec![pointer.const_null(); self.slots.len()];
            let methods = program.vtables().get(index).map(|table| &table.methods);
            for (method, run) in methods.into_iter().flatten() {
                if let Some(function) = self.functions.get(run)
                    && self.called.contains(method)
                {
                    slots[self.slot(*method)? as usize] =
                        function.as_global_value().as_pointer_value();
                }
            }
            global.set_initializer(&pointer.const_array(&slots));
        }
        Ok(())
    }
}
