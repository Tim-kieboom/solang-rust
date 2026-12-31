//! The arguments of the program: `main` keeps what C gives it, and the functions that `std.env` declares read
//! it there.

use inkwell::{
    module::Linkage,
    types::BasicTypeEnum,
    values::{FunctionValue, PointerValue},
};

use crate::{CodegenError, Unit};

const COUNT: &str = "solArgumentCount";
const ARGUMENT: &str = "solArgument";
const COUNT_GLOBAL: &str = "solArgc";
const VECTOR_GLOBAL: &str = "solArgv";

impl<'c> Unit<'c, '_> {
    /// Keeps `argc` and `argv` of C's `main`.
    pub(crate) fn keep_arguments(&mut self, main: FunctionValue<'c>) -> Result<(), CodegenError> {
        let i64 = self.context.i64_type();
        let (Some(count), Some(vector)) = (main.get_nth_param(0), main.get_nth_param(1)) else {
            return Err(CodegenError::NotSupported(
                "a `main` without its parameters",
            ));
        };
        let count = self
            .builder
            .build_int_s_extend(count.into_int_value(), i64, "")?;
        let into = self.argument_global(COUNT_GLOBAL, i64.into());
        self.builder.build_store(into, count)?;
        let into = self.argument_global(VECTOR_GLOBAL, self.pointer().into());
        self.builder.build_store(into, vector)?;
        Ok(())
    }

    /// Writes the functions that read the arguments, those of them that the program declared.
    pub(crate) fn define_arguments(&mut self) -> Result<(), CodegenError> {
        let i64 = self.context.i64_type();
        if let Some(function) = self.module.get_function(COUNT) {
            self.start(function);
            let from = self.argument_global(COUNT_GLOBAL, i64.into());
            let count = self.builder.build_load(i64, from, "")?;
            self.builder.build_return(Some(&count))?;
        }
        if let Some(function) = self.module.get_function(ARGUMENT) {
            self.start(function);
            let pointer = self.pointer();
            let from = self.argument_global(VECTOR_GLOBAL, pointer.into());
            let vector = self.builder.build_load(pointer, from, "")?;
            let Some(index) = function.get_nth_param(0) else {
                return Err(CodegenError::NotSupported("`solArgument` without an index"));
            };
            // SAFETY: `std` asks only for indexes below the count
            let element = unsafe {
                self.builder.build_gep(
                    pointer,
                    vector.into_pointer_value(),
                    &[index.into_int_value()],
                    "",
                )?
            };
            let text = self.builder.build_load(pointer, element, "")?;
            // a `Ptr` is a number in sol
            match function.get_type().get_return_type() {
                Some(BasicTypeEnum::IntType(number)) => {
                    let address =
                        self.builder
                            .build_ptr_to_int(text.into_pointer_value(), number, "")?;
                    self.builder.build_return(Some(&address))?;
                }
                _ => {
                    self.builder.build_return(Some(&text))?;
                }
            }
        }
        Ok(())
    }

    fn start(&mut self, function: FunctionValue<'c>) {
        function.set_linkage(Linkage::Internal);
        let block = self.context.append_basic_block(function, "entry");
        self.builder.position_at_end(block);
        self.builder.unset_current_debug_location();
    }

    fn argument_global(&self, name: &str, r#type: BasicTypeEnum<'c>) -> PointerValue<'c> {
        if let Some(global) = self.module.get_global(name) {
            return global.as_pointer_value();
        }
        let global = self.module.add_global(r#type, None, name);
        global.set_linkage(Linkage::Internal);
        global.set_initializer(&r#type.const_zero());
        global.as_pointer_value()
    }
}
