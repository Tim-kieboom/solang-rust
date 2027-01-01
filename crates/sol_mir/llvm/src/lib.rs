//! The LLVM backend: an object file from concrete MIR and the shared layouts (pipeline plan, slice 5).
//!
//! Every local is memory of the size and alignment of its layout, as in the interpreter, so a value has the same
//! bytes in both. A function of sol takes and returns small values as themselves and larger ones by where they
//! are, as `passing` says; the arguments are its own copies. It also returns whether it is left for a panic: the
//! caller then goes to its cleanup, which drops what is live, and returns the same, up to `main` (GRAMMAR 5.30).
//! A panic while that goes on aborts.
//!
//! All of it is behind the `backend` feature, so that the workspace builds without LLVM.

#![cfg(feature = "backend")]

mod arguments;
mod attributes;
mod function;
mod names;
mod objects;
mod operator;
mod passing;
mod storage;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;

use ast::ArrayKind;
use collect::DefId;
use inkwell::basic_block::BasicBlock;
use inkwell::builder::{Builder, BuilderError};
use inkwell::context::Context;
use inkwell::intrinsics::Intrinsic;
use inkwell::module::{Linkage, Module};
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::{CodeModel, FileType, InitializationConfig, RelocMode, TargetMachine};
use inkwell::types::{BasicMetadataTypeEnum, BasicTypeEnum, FloatType};
use inkwell::values::{BasicMetadataValueEnum, FunctionValue, GlobalValue, PointerValue};
use inkwell::{AddressSpace, IntPredicate, OptimizationLevel};
use layout::{CrateLayouts, Layout};
use mir::{Body, FunctionRef};
use resolve::Crates;
use thir::{Shape, Shapes, Type, TypeId};
use vocab::{InternalType, PointerWidth, Target};

use passing::{Passed, Signature};

/// What is compiled: a monomorphized program.
#[derive(Debug, Clone, Copy)]
pub struct Program<'a> {
    pub program: &'a mono::Program,
    /// the layouts of its types
    pub layouts: &'a CrateLayouts,
    /// names its definitions
    pub crates: &'a Crates,
    pub target: Target,
    /// whether C's `main` writes the bytes of what the entry returns to standard output, or those of the text
    /// it returns; for tests, which run functions that are not `main`
    pub show_result: bool,
}

/// How much LLVM improves the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Optimization {
    /// The code as the backend writes it: every local is in memory and every call is there.
    None,
    /// What `-O2` of a C compiler does.
    Full,
}

impl Optimization {
    fn level(self) -> OptimizationLevel {
        match self {
            Self::None => OptimizationLevel::None,
            Self::Full => OptimizationLevel::Default,
        }
    }
}

/// The status of a process that ends for a panic.
const PANIC_STATUS: u64 = 101;

/// Why there is no object file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CodegenError {
    /// something the backend cannot compile yet
    #[error("the LLVM backend cannot compile {0} yet")]
    NotSupported(&'static str),
    #[error("LLVM: {0}")]
    Llvm(String),
}

impl From<BuilderError> for CodegenError {
    fn from(error: BuilderError) -> Self {
        Self::Llvm(error.to_string())
    }
}

/// Writes the object file of the program whose entry is run by C's `main`.
pub fn compile(
    program: Program<'_>,
    optimization: Optimization,
    object: &Path,
) -> Result<(), CodegenError> {
    with_module(program, optimization, |module, machine| {
        verify(module)?;
        optimize(module, machine, optimization)?;
        machine
            .write_to_file(module, FileType::Object, object)
            .map_err(|error| CodegenError::Llvm(error.to_string()))
    })
}

/// The LLVM code of the program as text. Without optimization also when LLVM would not accept it.
pub fn code(program: Program<'_>, optimization: Optimization) -> Result<String, CodegenError> {
    with_module(program, optimization, |module, machine| {
        if optimization != Optimization::None {
            verify(module)?;
        }
        optimize(module, machine, optimization)?;
        Ok(module.print_to_string().to_string())
    })
}

/// The assembly of the program as text, in the syntax of the GNU assembler.
pub fn assembly(program: Program<'_>, optimization: Optimization) -> Result<String, CodegenError> {
    with_module(program, optimization, |module, machine| {
        verify(module)?;
        optimize(module, machine, optimization)?;
        let written = machine
            .write_to_memory_buffer(module, FileType::Assembly)
            .map_err(|error| CodegenError::Llvm(error.to_string()))?;
        Ok(String::from_utf8_lossy(written.as_slice()).into_owned())
    })
}

/// The LLVM code and the assembly of one program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texts {
    pub code: String,
    pub assembly: String,
}

/// What [`code`] and [`assembly`] give, from one module, built and optimized once.
pub fn texts(program: Program<'_>, optimization: Optimization) -> Result<Texts, CodegenError> {
    with_module(program, optimization, |module, machine| {
        verify(module)?;
        optimize(module, machine, optimization)?;
        // before the assembly is written, which changes the module
        let code = module.print_to_string().to_string();
        let written = machine
            .write_to_memory_buffer(module, FileType::Assembly)
            .map_err(|error| CodegenError::Llvm(error.to_string()))?;
        let assembly = String::from_utf8_lossy(written.as_slice()).into_owned();
        Ok(Texts { code, assembly })
    })
}

fn verify(module: &Module<'_>) -> Result<(), CodegenError> {
    module
        .verify()
        .map_err(|error| CodegenError::Llvm(error.to_string()))
}

/// Runs the passes of LLVM over `module`, which has to be valid.
fn optimize(
    module: &Module<'_>,
    machine: &TargetMachine,
    optimization: Optimization,
) -> Result<(), CodegenError> {
    if optimization == Optimization::None {
        return Ok(());
    }
    module
        .run_passes("default<O2>", machine, PassBuilderOptions::create())
        .map_err(|error| CodegenError::Llvm(error.to_string()))
}

/// Builds the module of `program` and gives it to `finish`.
fn with_module<T>(
    program: Program<'_>,
    optimization: Optimization,
    finish: impl FnOnce(&Module<'_>, &TargetMachine) -> Result<T, CodegenError>,
) -> Result<T, CodegenError> {
    if program.target.pointer_width != PointerWidth::Bits64 {
        return Err(CodegenError::NotSupported("for a 32-bit target"));
    }
    inkwell::targets::Target::initialize_x86(&InitializationConfig::default());
    let triple = TargetMachine::get_default_triple();
    let machine = inkwell::targets::Target::from_triple(&triple)
        .map_err(|error| CodegenError::Llvm(error.to_string()))?
        .create_target_machine(
            &triple,
            "generic",
            "",
            optimization.level(),
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or(CodegenError::NotSupported("for this machine"))?;

    let context = Context::create();
    let module = context.create_module("sol");
    module.set_triple(&triple);
    module.set_data_layout(&machine.get_target_data().get_data_layout());
    let mut unit = Unit {
        context: &context,
        module,
        builder: context.create_builder(),
        program,
        functions: HashMap::new(),
        pending: VecDeque::new(),
        slots: slots(program.program),
        tables: BTreeMap::new(),
        called: HashSet::new(),
        start_panic: None,
        texts: HashMap::new(),
    };
    unit.entry()?;
    loop {
        while let Some(function) = unit.pending.pop_front() {
            function::define(&mut unit, &function)?;
        }
        if !unit.fill_tables()? {
            break;
        }
    }
    unit.write_tables()?;
    unit.define_arguments()?;
    finish(&unit.module, &machine)
}

/// Every method that a table of `program` has, each once.
fn slots(program: &mono::Program) -> Vec<DefId> {
    let mut slots = Vec::new();
    for (method, _) in program.vtables().iter().flat_map(|table| &table.methods) {
        if !slots.contains(method) {
            slots.push(*method);
        }
    }
    slots
}

/// The module that is being written.
struct Unit<'c, 'p> {
    context: &'c Context,
    module: Module<'c>,
    builder: Builder<'c>,
    program: Program<'p>,
    functions: HashMap<FunctionRef, FunctionValue<'c>>,
    /// what is declared and has no body yet
    pending: VecDeque<FunctionRef>,
    /// the methods in the order of the slots of a table
    slots: Vec<DefId>,
    /// the tables that an object is made with, by their number in the program
    tables: BTreeMap<usize, GlobalValue<'c>>,
    /// the methods that are called through an object
    called: HashSet<DefId>,
    /// the function that every panic starts with, made when the first one is compiled
    start_panic: Option<FunctionValue<'c>>,
    /// where each text that is a constant of the program is
    texts: HashMap<Box<[u8]>, PointerValue<'c>>,
}

impl<'c> Unit<'c, '_> {
    /// The function of `function`, whose body is written later when this is the first use.
    fn function(&mut self, function: &FunctionRef) -> Result<FunctionValue<'c>, CodegenError> {
        if let Some(value) = self.functions.get(function) {
            return Ok(*value);
        }
        let body = self
            .program
            .program
            .body(function)
            .ok_or(CodegenError::NotSupported("a function without a body"))?;
        let signature = self.signature_of(body)?;
        let r#type = self.function_type(&signature);
        let Program {
            program, crates, ..
        } = self.program;
        let name = names::function(crates, program.types(), function);
        let value = self
            .module
            .add_function(&name, r#type, Some(Linkage::Internal));
        self.describe(value, body, &signature);
        self.functions.insert(function.clone(), value);
        self.pending.push_back(function.clone());
        Ok(value)
    }

    pub(crate) fn signature_of(&self, body: &Body) -> Result<Signature<'c>, CodegenError> {
        let parameters = body.parameters().iter();
        self.signature(
            parameters.map(|local| body.local(*local).r#type),
            body.local(body.return_local()).r#type,
        )
    }

    fn layout(&self, r#type: TypeId) -> Result<&Layout, CodegenError> {
        self.program
            .layouts
            .of(r#type)
            .ok_or(CodegenError::NotSupported("a type without a layout"))
    }

    /// What the entry is handed when it takes the `System`: zeroes, as 0 is the backend of the operating
    /// system.
    fn handed(&mut self) -> Result<Vec<BasicMetadataValueEnum<'c>>, CodegenError> {
        let program = self.program.program;
        let body = program
            .body(program.entry())
            .ok_or(CodegenError::NotSupported("a `main` without a body"))?;
        let Some(&parameter) = body.parameters().first() else {
            return Ok(Vec::new());
        };
        let r#type = body.local(parameter).r#type;
        let size = u32::try_from(self.layout(r#type)?.size)
            .map_err(|_| CodegenError::NotSupported("a value this large"))?;
        let bytes = self.context.i8_type().array_type(size);
        let value = self.builder.build_alloca(bytes, "system")?;
        if let Some(instruction) = value.as_instruction() {
            instruction
                .set_alignment(8)
                .map_err(|error| CodegenError::Llvm(error.to_string()))?;
        }
        self.builder.build_store(value, bytes.const_zero())?;
        let passed = self.passed(r#type)?;
        self.given(value, &passed)
    }

    /// C's `main`, which runs the entry of the program. It ends with status 1 when that returns an `Err`,
    /// which is printed by then.
    fn entry(&mut self) -> Result<(), CodegenError> {
        let program = self.program.program;
        let entry = self.function(program.entry())?;
        let report = match program.report() {
            Some(report) => Some(self.function(report)?),
            None => None,
        };
        let returned_type = program
            .body(program.entry())
            .map(|body| body.local(body.return_local()).r#type)
            .ok_or(CodegenError::NotSupported("a `main` without a body"))?;
        let layout = self.layout(returned_type)?;
        let (size, align) = (layout.size, layout.align);

        let i32 = self.context.i32_type();
        let parameters = [i32.into(), self.pointer().into()];
        let main = self
            .module
            .add_function("main", i32.fn_type(&parameters, false), None);
        self.never_unwinds(main);
        let block = self.context.append_basic_block(main, "entry");
        self.builder.position_at_end(block);
        self.keep_arguments(main)?;
        let size =
            u32::try_from(size).map_err(|_| CodegenError::NotSupported("a value this large"))?;
        let bytes = self.context.i8_type().array_type(size);
        let result = self.builder.build_alloca(bytes, "result")?;
        if let Some(instruction) = result.as_instruction() {
            instruction
                .set_alignment(u32::try_from(align).unwrap_or(1))
                .map_err(|error| CodegenError::Llvm(error.to_string()))?;
        }
        let panicked = self.context.append_basic_block(main, "panicked");
        let returned = self.passed(returned_type)?;
        let handed = self.handed()?;
        self.call_from_main(entry, &handed, (&returned, result), panicked)?;
        if self.program.show_result {
            self.show_result(result, returned_type, u64::from(size))?;
        }
        let status = match report {
            Some(report) => {
                // whether the result was an `Err`, a `bool`
                let i8 = self.context.i8_type();
                let failed = self.builder.build_alloca(i8, "failed")?;
                let flag = program
                    .report()
                    .and_then(|report| program.body(report))
                    .map(|body| body.local(body.return_local()).r#type)
                    .ok_or(CodegenError::NotSupported("a report without a body"))?;
                let flag = self.passed(flag)?;
                let arguments = self.given(result, &returned)?;
                self.call_from_main(report, &arguments, (&flag, failed), panicked)?;
                let failed = self.builder.build_load(i8, failed, "")?;
                self.builder
                    .build_int_z_extend(failed.into_int_value(), i32, "")?
            }
            None => i32.const_zero(),
        };
        self.builder.build_return(Some(&status))?;
        self.builder.position_at_end(panicked);
        let status = i32.const_int(PANIC_STATUS, false);
        self.builder.build_return(Some(&status))?;
        Ok(())
    }

    /// Whether `r#type` is `&str`: a reference to a `distinct []u8`.
    fn is_text(&self, r#type: TypeId) -> bool {
        let program = self.program.program;
        let Type::Reference { inner, .. } = program.types().get(r#type) else {
            return false;
        };
        let Type::Named { def, arguments } = program.types().get(*inner) else {
            return false;
        };
        let arguments: Box<[_]> = arguments.iter().copied().collect();
        let Some(Shape::Distinct(held)) = program.shape_of(*def, &arguments) else {
            return false;
        };
        let Type::Array {
            kind: ArrayKind::NoLen,
            element,
        } = program.types().get(held)
        else {
            return false;
        };
        matches!(
            program.types().get(*element),
            Type::Primitive(InternalType::U8)
        )
    }

    /// Writes what the entry returned, at `result`, of the type `r#type` and `size` bytes.
    fn show_result(
        &mut self,
        result: PointerValue<'c>,
        r#type: TypeId,
        size: u64,
    ) -> Result<(), CodegenError> {
        let (i32, i64) = (self.context.i32_type(), self.context.i64_type());
        let (from, length) = match self.is_text(r#type) {
            // the address and then the length
            true => {
                let pointer = self.pointer();
                let from = self.builder.build_load(pointer, result, "")?;
                let eight = i64.const_int(8, false);
                // SAFETY: a reference to a text is 16 bytes
                let second = unsafe {
                    self.builder
                        .build_gep(self.context.i8_type(), result, &[eight], "")?
                };
                let length = self.builder.build_load(i64, second, "")?;
                (from.into_pointer_value(), length.into_int_value())
            }
            false => (result, i64.const_int(size, false)),
        };
        let write = self.external(
            "write",
            &[i32.into(), self.pointer().into(), i64.into()],
            Some(i64.into()),
        )?;
        let arguments = [i32.const_int(1, false).into(), from.into(), length.into()];
        self.builder.build_call(write, &arguments, "")?;
        Ok(())
    }

    /// Calls a function of sol in C's `main`, which goes to `panicked` when it is left for a panic. The result
    /// is of the given kind and goes to the given place.
    fn call_from_main(
        &mut self,
        function: FunctionValue<'c>,
        arguments: &[BasicMetadataValueEnum<'c>],
        (result, into): (&Passed<'c>, PointerValue<'c>),
        panicked: BasicBlock<'c>,
    ) -> Result<(), CodegenError> {
        let mut values = match result {
            Passed::Memory => vec![into.into()],
            Passed::Direct(_) => Vec::new(),
        };
        values.extend(arguments);
        let call = self.builder.build_call(function, &values, "")?;
        let left = self.left(call)?;
        let main = panicked
            .get_parent()
            .ok_or(CodegenError::NotSupported("a block without a function"))?;
        let next = self.context.append_basic_block(main, "returned");
        self.builder
            .build_conditional_branch(left, panicked, next)?;
        self.builder.position_at_end(next);
        self.keep(call, result, into)
    }

    /// A function of C, declared the first time it is used.
    fn external(
        &mut self,
        symbol: &str,
        parameters: &[BasicMetadataTypeEnum<'c>],
        result: Option<BasicTypeEnum<'c>>,
    ) -> Result<FunctionValue<'c>, CodegenError> {
        let r#type = match result {
            Some(result) => inkwell::types::BasicType::fn_type(&result, parameters, false),
            None => self.context.void_type().fn_type(parameters, false),
        };
        match self.module.get_function(symbol) {
            Some(declared) if declared.get_type() == r#type => Ok(declared),
            Some(_) => Err(CodegenError::NotSupported(
                "a symbol that is declared with two signatures",
            )),
            None => {
                let function = self.module.add_function(symbol, r#type, None);
                self.never_unwinds(function);
                Ok(function)
            }
        }
    }

    /// The type of LLVM for `r#type`, when that is a floating point number.
    fn c_float(&self, r#type: TypeId) -> Option<FloatType<'c>> {
        match self.program.program.types().get(r#type) {
            Type::Primitive(InternalType::F32) => Some(self.context.f32_type()),
            Type::Primitive(InternalType::F64) => Some(self.context.f64_type()),
            _ => None,
        }
    }

    /// Says that `memory`, an `alloca`, is in use from here on, without a value, or not any more.
    fn mark(&self, memory: PointerValue<'c>, begins: bool) -> Result<(), CodegenError> {
        let name = match begins {
            true => "llvm.lifetime.start",
            false => "llvm.lifetime.end",
        };
        let marker = Intrinsic::find(name)
            .and_then(|it| it.get_declaration(&self.module, &[self.pointer().into()]))
            .ok_or(CodegenError::NotSupported("this version of LLVM"))?;
        self.builder.build_call(marker, &[memory.into()], "")?;
        Ok(())
    }

    /// Starts a panic, after writing `message` to the error stream. The caller leaves the function.
    fn panic(&mut self, message: &str) -> Result<(), CodegenError> {
        let (i32, i64) = (self.context.i32_type(), self.context.i64_type());
        if !message.is_empty() {
            let write = self.external(
                "write",
                &[i32.into(), self.pointer().into(), i64.into()],
                Some(i64.into()),
            )?;
            let text = self.text(message.as_bytes())?;
            let length = i64.const_int(message.len() as u64, false);
            let arguments = [i32.const_int(2, false).into(), text.into(), length.into()];
            self.builder.build_call(write, &arguments, "")?;
        }
        let start = self.start_panic()?;
        self.builder.build_call(start, &[], "")?;
        Ok(())
    }

    /// Notes that the program is panicking, and aborts when it was already: a `drop` that ran because of a
    /// panic panicked.
    fn start_panic(&mut self) -> Result<FunctionValue<'c>, CodegenError> {
        if let Some(function) = self.start_panic {
            return Ok(function);
        }
        let i8 = self.context.i8_type();
        let panicking = self.module.add_global(i8, None, "runtime.panicking");
        panicking.set_initializer(&i8.const_zero());
        panicking.set_linkage(Linkage::Internal);
        let r#type = self.context.void_type().fn_type(&[], false);
        let function = self
            .module
            .add_function("runtime.panic", r#type, Some(Linkage::Internal));
        self.never_unwinds(function);
        let abort = self.external("abort", &[], None)?;

        let builder = self.context.create_builder();
        let entry = self.context.append_basic_block(function, "entry");
        let twice = self.context.append_basic_block(function, "twice");
        let first = self.context.append_basic_block(function, "first");
        builder.position_at_end(entry);
        let already = builder
            .build_load(i8, panicking.as_pointer_value(), "")?
            .into_int_value();
        let already = builder.build_int_compare(IntPredicate::NE, already, i8.const_zero(), "")?;
        builder.build_conditional_branch(already, twice, first)?;
        builder.position_at_end(twice);
        builder.build_call(abort, &[], "")?;
        builder.build_unreachable()?;
        builder.position_at_end(first);
        builder.build_store(panicking.as_pointer_value(), i8.const_int(1, false))?;
        builder.build_return(None)?;
        self.start_panic = Some(function);
        Ok(function)
    }

    /// Where the bytes of `text` are, as a constant of the program.
    fn text(&mut self, text: &[u8]) -> Result<PointerValue<'c>, CodegenError> {
        if let Some(&pointer) = self.texts.get(text) {
            return Ok(pointer);
        }
        let bytes = self.context.const_string(text, false);
        let global = self.module.add_global(
            bytes.get_type(),
            None,
            &names::text(&String::from_utf8_lossy(text)),
        );
        global.set_initializer(&bytes);
        global.set_constant(true);
        global.set_linkage(Linkage::Private);
        // the tags of a list of variants are read as numbers of up to this size
        global.set_alignment(8);
        let pointer = global.as_pointer_value();
        self.texts.insert(text.into(), pointer);
        Ok(pointer)
    }

    fn pointer(&self) -> inkwell::types::PointerType<'c> {
        self.context.ptr_type(AddressSpace::default())
    }
}
