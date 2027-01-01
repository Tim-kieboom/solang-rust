//! Monomorphization: from one function, the concrete program that it reaches. Every generic function and type
//! is copied for each set of type arguments it is used with, and the types of every crate come to be in one
//! table, since an instance of a generic of `std` may name a type of the user (pipeline plan, "Monomorphization
//! before the interpreter").

mod copies;
mod derived;
mod drops;
mod fault;

pub use fault::{MonoFault, MonoFaultKind, MonoFaultTag};

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use thir::{CallKind, Closure};

use ast::{ArrayKind, CrateId, Mutable};
use collect::{DefId, DefKind};
use faults::Faultable;
use mir::{Body, Callee, Constant, ConstantKind, FunctionRef, Mir, Rvalue};
use resolve::Crates;
use thir::{Item, Shape, Shapes, Thir, Type, TypeId, TypeTable};
use utils::{collections::array::Arr, span::Span, visualize::Writer};
use vocab::InternalType;

/// How deep instantiations may go, from the function that is run (pipeline plan, "Runaway instantiation").
pub const DEPTH_LIMIT: usize = 128;

/// One compiled crate, as it is before monomorphization.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    pub mir: &'a Mir,
    pub thir: &'a Thir,
}

/// A function that is not written in sol.
#[derive(Debug, Clone)]
pub struct Foreign {
    pub symbol: Box<str>,
    pub parameters: Box<[TypeId]>,
    pub return_type: TypeId,
}

/// The methods of a trait object for one type that becomes it: what its second word stands for.
#[derive(Debug, Clone)]
pub struct VTable {
    /// the type of the value
    pub concrete: TypeId,
    /// the `dyn Trait` it is
    pub object: TypeId,
    /// each method of the object, with what runs for the type
    pub methods: Vec<(DefId, FunctionRef)>,
}

/// A program without type parameters.
#[derive(Debug, Clone)]
pub struct Program {
    missing: Vec<Missing>,
    /// the functions it calls that have no body to copy: foreign ones, and those a fault left without one
    bodiless: Vec<DefId>,
    entry: FunctionRef,
    /// what takes the result of an entry that returns a `Res`
    report: Option<FunctionRef>,
    types: TypeTable,
    bodies: BTreeMap<FunctionRef, Body>,
    shapes: BTreeMap<(DefId, Box<[TypeId]>), Shape>,
    /// the bytes of the tag of each enum that says so
    tags: BTreeMap<DefId, u64>,
    /// every `extern "C"` declaration, also one that nothing calls
    foreign: BTreeMap<DefId, Foreign>,
    vtables: Vec<VTable>,
    /// the calls that go through the table of the object they are made on
    virtual_calls: HashSet<FunctionRef>,
    /// `Ptr` and `PtrMut` of `std`: addresses
    pointers: Vec<DefId>,
    /// how many functions and shapes were instantiated to make it
    instantiated: usize,
    /// the types whose drop was worked out, and the impls looked at for a `drop` of them
    drop_lookups: u64,
}

impl Program {
    /// How many instances were made: each function and each shape of a type, once for each set of types. A
    /// count that does not depend on the machine, for the benchmarks.
    pub fn instantiated(&self) -> usize {
        self.instantiated
    }

    /// The types whose drop was worked out, and the impls looked at for a `drop` of them, each time: a count
    /// that does not depend on the machine, for the benchmarks.
    pub fn drop_lookups(&self) -> u64 {
        self.drop_lookups
    }

    /// The function the program was made from.
    /// The instances of templates that the program reaches and that are not typed yet: a program with any of
    /// them cannot run.
    pub fn missing(&self) -> &[Missing] {
        &self.missing
    }

    /// The functions that are called and have no body: a run that reaches one of them ends there.
    pub fn bodiless(&self) -> &[DefId] {
        &self.bodiless
    }

    pub fn entry(&self) -> &FunctionRef {
        &self.entry
    }

    pub fn report(&self) -> Option<&FunctionRef> {
        self.report.as_ref()
    }

    pub fn types(&self) -> &TypeTable {
        &self.types
    }

    pub fn body(&self, function: &FunctionRef) -> Option<&Body> {
        self.bodies.get(function)
    }

    /// Every body, in definition order and then by type arguments.
    pub fn bodies(&self) -> impl Iterator<Item = (&FunctionRef, &Body)> {
        self.bodies.iter()
    }

    /// What `r#type` points at, when it is a `Ptr<T>` or a `PtrMut<T>`.
    pub fn pointee(&self, r#type: TypeId) -> Option<TypeId> {
        match self.types.get(r#type) {
            Type::Named { def, arguments } if self.pointers.contains(def) => {
                arguments.first().copied()
            }
            _ => None,
        }
    }

    /// The tables, in the order an object names them.
    pub fn vtables(&self) -> &[VTable] {
        &self.vtables
    }

    /// Which table an object `object` of a value of `concrete` has.
    pub fn vtable_of(&self, concrete: TypeId, object: TypeId) -> Option<usize> {
        self.vtables
            .iter()
            .position(|table| table.concrete == concrete && table.object == object)
    }

    /// Whether the call of `function` runs what the table of its object says: the object is the last type
    /// argument, `This`.
    pub fn is_virtual(&self, function: &FunctionRef) -> bool {
        self.virtual_calls.contains(function)
    }

    pub fn foreign(&self, function: DefId) -> Option<&Foreign> {
        self.foreign.get(&function)
    }

    pub fn foreign_functions(&self) -> impl Iterator<Item = &Foreign> {
        self.foreign.values()
    }

    /// Whether what a `&` to a value of `r#type` reaches may be changed: it is a `Cell`, holds one, or could.
    pub fn holds_cell(&self, r#type: TypeId) -> bool {
        self.holds_cell_in(r#type, &mut HashSet::new())
    }

    fn holds_cell_in(&self, r#type: TypeId, seen: &mut HashSet<TypeId>) -> bool {
        if !seen.insert(r#type) {
            return false;
        }
        let mut part = |part: TypeId| self.holds_cell_in(part, seen);
        match self.types.get(r#type) {
            Type::Named { def, arguments } => {
                if Some(*def) == self.types.cell() || arguments.iter().any(|&it| part(it)) {
                    return true;
                }
                match self.shape_of(*def, arguments) {
                    Some(Shape::Struct(fields)) => fields.iter().any(|&it| part(it)),
                    Some(Shape::Distinct(base)) => part(base),
                    Some(Shape::Enum(variants)) => variants.iter().flatten().any(|&it| part(it)),
                    None => false,
                }
            }
            Type::Reference { inner, .. } | Type::Pointer(inner) => part(*inner),
            Type::Tuple(parts) => parts.iter().any(|&it| part(it)),
            Type::Array { element, .. } => part(*element),
            // what stands behind it is not known here
            Type::Dyn { .. } => true,
            _ => false,
        }
    }
}

impl Shapes for Program {
    fn tag_of(&self, def: DefId) -> Option<u64> {
        self.tags.get(&def).copied()
    }

    fn shape_of(&self, def: DefId, arguments: &[TypeId]) -> Option<Shape> {
        self.shapes.get(&(def, arguments.into())).cloned()
    }
}

/// A template with type arguments that no body was typed for.
#[derive(Debug, Clone)]
pub struct Missing {
    pub function: DefId,
    /// types of the program's table
    pub generics: Box<[TypeId]>,
    /// where it is first used
    pub span: Span,
    /// `size<u8>`
    pub name: String,
}

/// What prints the `Err` of a `main`: `function<E>`, where `error` is the `E` that the `main` of `krate`
/// returns.
#[derive(Debug, Clone, Copy)]
pub struct Report {
    pub function: DefId,
    pub krate: CrateId,
    pub error: TypeId,
}

/// What of `std` monomorphization has to know.
#[derive(Debug)]
pub struct Standard {
    /// `Ptr` and `PtrMut`
    pub pointers: Vec<DefId>,
    /// `Drop`
    pub drop_trait: Option<DefId>,
    /// the struct that holds what a `[]T` does
    pub boxed_array: Option<DefId>,
    /// what drops the elements of a `[N]T`
    pub drop_slice: Option<DefId>,
    /// gives back the memory of a `*T`
    pub free_box: Option<DefId>,
    /// the traits whose methods a `&T` takes from `T`
    pub reference_traits: Vec<DefId>,
    /// `PartialEq` and `Debug`, whose methods of an enum are written here
    pub partial_eq: Option<DefId>,
    /// its `partialCmp` of a `distinct` type is that of the base, as `eq` is
    pub partial_ord: Option<DefId>,
    pub hash: Option<DefId>,
    pub debug: Option<DefId>,
    /// the function that writes a text into a `Formatter`
    pub write_text: Option<DefId>,
    /// what `.copy` calls, whose body is written here for each type; with what it calls for a `[dyn]T`
    /// and a `str`
    pub copy_value: Option<DefId>,
    pub copy_items: Option<DefId>,
    pub copy_str: Option<DefId>,
}

/// The program that runs `entry`, a function without parameters of types. `crates` says where the definitions
/// are.
pub fn monomorphize(
    sources: &[Source<'_>],
    crates: &Crates,
    entry: FunctionRef,
    report: Option<Report>,
    standard: Standard,
) -> Result<Program, MonoFault> {
    let Standard {
        pointers,
        drop_trait,
        boxed_array,
        drop_slice,
        free_box,
        reference_traits,
        partial_eq,
        partial_ord,
        hash,
        debug,
        write_text,
        copy_value,
        copy_items,
        copy_str,
    } = standard;
    let mut types = TypeTable::new();
    types.set_dyn_array(
        sources
            .iter()
            .find_map(|source| source.thir.types().dyn_array()),
    );
    types.set_cell(sources.iter().find_map(|source| source.thir.types().cell()));
    let mut builder = Builder {
        sources,
        crates,
        drop_trait,
        boxed_array,
        drop_slice,
        free_box,
        reference_traits,
        partial_eq,
        partial_ord,
        hash,
        debug,
        write_text,
        copy_value,
        copy_items,
        copy_str,
        program: Program {
            missing: Vec::new(),
            bodiless: Vec::new(),
            entry: entry.clone(),
            report: None,
            types,
            bodies: BTreeMap::new(),
            shapes: BTreeMap::new(),
            tags: BTreeMap::new(),
            foreign: BTreeMap::new(),
            vtables: Vec::new(),
            virtual_calls: HashSet::new(),
            pointers,
            instantiated: 0,
            drop_lookups: 0,
        },
        instances: Vec::new(),
        functions: HashSet::new(),
        nominals: HashSet::new(),
        drop_needed: HashMap::new(),
        drop_methods: HashMap::new(),
        pending: VecDeque::new(),
    };
    builder.foreign_functions();
    builder.function(entry, None, Span::new_error());
    if let Some(report) = report {
        builder.report(report);
    }
    while let Some(index) = builder.pending.pop_front() {
        builder.instantiate(index)?;
    }
    builder.program.instantiated = builder.instances.len();
    Ok(builder.program)
}

/// Something to copy: a function, or the shape of a type.
#[derive(Debug, Clone)]
enum Wanted {
    Function(FunctionRef),
    Shape(DefId, Box<[TypeId]>),
}

#[derive(Debug, Clone)]
struct Instance {
    wanted: Wanted,
    /// the instance that asked for it first
    parent: Option<usize>,
    /// how many instances with type arguments lead to it, itself too
    depth: usize,
    /// where it was asked for
    span: Span,
}

struct Builder<'a> {
    sources: &'a [Source<'a>],
    crates: &'a Crates,
    drop_trait: Option<DefId>,
    boxed_array: Option<DefId>,
    drop_slice: Option<DefId>,
    free_box: Option<DefId>,
    reference_traits: Vec<DefId>,
    partial_eq: Option<DefId>,
    partial_ord: Option<DefId>,
    hash: Option<DefId>,
    debug: Option<DefId>,
    write_text: Option<DefId>,
    copy_value: Option<DefId>,
    copy_items: Option<DefId>,
    copy_str: Option<DefId>,
    program: Program,
    instances: Vec<Instance>,
    functions: HashSet<FunctionRef>,
    nominals: HashSet<(DefId, Box<[TypeId]>)>,
    pending: VecDeque<usize>,
    /// what [`Builder::needs_drop`] answered for each type
    drop_needed: HashMap<TypeId, bool>,
    /// what [`Builder::drop_method`] found for each type
    drop_methods: HashMap<TypeId, Option<FunctionRef>>,
}

impl<'a> Builder<'a> {
    fn source(&self, krate: CrateId) -> Option<Source<'a>> {
        self.sources
            .iter()
            .find(|source| source.mir.krate() == krate)
            .copied()
    }

    fn foreign_functions(&mut self) {
        for source in self.sources {
            for (def, item) in source.thir.items() {
                let Item::Function(signature) = item else {
                    continue;
                };
                let Some(foreign) = &signature.foreign else {
                    continue;
                };
                let table = source.thir.types();
                let parameters = signature
                    .parameters
                    .iter()
                    .map(|parameter| self.translate(table, parameter.r#type, &[], None))
                    .collect();
                let return_type = self.translate(table, signature.return_type, &[], None);
                let foreign = Foreign {
                    symbol: (&*foreign.symbol).into(),
                    parameters,
                    return_type,
                };
                self.program.foreign.insert(def, foreign);
            }
        }
    }

    fn report(&mut self, report: Report) {
        let Some(source) = self.source(report.krate) else {
            return;
        };
        let error = self.translate(source.thir.types(), report.error, &[], None);
        let function = FunctionRef {
            function: report.function,
            generics: Box::new([error]),
            default: None,
            callee: Default::default(),
        };
        self.program.report = Some(function.clone());
        self.function(function, None, Span::new_error());
    }

    fn function(&mut self, function: FunctionRef, parent: Option<usize>, span: Span) {
        if self.functions.insert(function.clone()) {
            let generic = !function.generics.is_empty();
            self.want(Wanted::Function(function), generic, parent, span);
        }
    }

    fn nominal(&mut self, def: DefId, arguments: Box<[TypeId]>, parent: Option<usize>) {
        if self.nominals.insert((def, arguments.clone())) {
            let generic = !arguments.is_empty();
            let span = parent.map_or_else(Span::new_error, |parent| self.instances[parent].span);
            self.want(Wanted::Shape(def, arguments), generic, parent, span);
        }
    }

    fn want(&mut self, wanted: Wanted, generic: bool, parent: Option<usize>, span: Span) {
        let depth = parent.map_or(0, |parent| self.instances[parent].depth) + usize::from(generic);
        self.pending.push_back(self.instances.len());
        self.instances.push(Instance {
            wanted,
            parent,
            depth,
            span,
        });
    }

    fn instantiate(&mut self, index: usize) -> Result<(), MonoFault> {
        let instance = self.instances[index].clone();
        if instance.depth > DEPTH_LIMIT {
            let kind = MonoFaultKind::InstantiationTooDeep {
                limit: DEPTH_LIMIT,
                chain: self.chain(index),
            };
            return Err(MonoFault::new_error(kind, instance.span));
        }
        match instance.wanted {
            Wanted::Function(function) => self.body(index, function),
            Wanted::Shape(def, arguments) => self.shape(index, def, arguments),
        }
        Ok(())
    }

    /// Copies the body of `function`. One that is not there stays away: a foreign function has none, and the
    /// run says so of any other.
    fn body(&mut self, index: usize, function: FunctionRef) {
        if self.is_glue(&function) {
            let body = self.glue(index, &function);
            self.program.bodies.insert(function, body);
            return;
        }
        // before the default body of the trait, which is not one of a reference or of an enum
        if let Some(body) = self
            .shim(index, &function)
            .or_else(|| self.forwarding(index, &function))
            .or_else(|| self.through_reference(index, &function))
            .or_else(|| self.derived(index, &function))
            .or_else(|| self.copied(index, &function))
        {
            self.finish(index, function, body);
            return;
        }
        let Some(source) = self.source(function.function.krate()) else {
            return;
        };
        let body = match function.default {
            Some(position) => source.mir.default_value(function.function, position),
            None => source.mir.body(function.function),
        };
        let is_template = function.default.is_none() && source.thir.is_template(function.function);
        let body = match is_template {
            true => match self.instance(source, &function, index) {
                Some(body) => Some(body),
                None => return,
            },
            false => body,
        };
        let body = match body.cloned() {
            Some(mut body) => {
                let table = source.mir.types();
                body.map_types(|r#type| {
                    self.translate(table, r#type, &function.generics, Some(index))
                });
                body
            }
            None => match self.prints_value(index, &function) {
                Some(body) => body,
                None => {
                    self.program.bodiless.push(function.function);
                    return;
                }
            },
        };
        self.finish(index, function, body);
    }

    /// Follows what `body`, that of `function`, calls and drops.
    fn finish(&mut self, index: usize, function: FunctionRef, mut body: Body) {
        let mut calls = Vec::new();
        let mut virtual_calls = Vec::new();
        body.map_calls(|callee, span| {
            if let Some(closure) = self.closure_of(callee) {
                *callee = closure;
            }
            if self.through_object(callee) {
                virtual_calls.push(callee.clone());
                return;
            }
            if let Some(implemented) = self.implemented(callee) {
                *callee = implemented;
            }
            calls.push((callee.clone(), span));
        });
        self.program.virtual_calls.extend(virtual_calls);
        self.vtables(&body, index);
        for (callee, span) in calls {
            self.function(callee, Some(index), span);
        }
        self.drops(&mut body, index);
        self.program.bodies.insert(function, body);
    }

    /// The body of a template that was typed for the type arguments of `function`. When there is none, that
    /// is noted.
    fn instance(
        &mut self,
        source: Source<'a>,
        function: &FunctionRef,
        index: usize,
    ) -> Option<&'a Body> {
        for (def, arguments, body) in source.mir.instances() {
            if def != function.function || arguments.len() != function.generics.len() {
                continue;
            }
            let table = source.mir.types();
            let arguments: Vec<_> = arguments
                .iter()
                .map(|argument| self.translate(table, *argument, &[], Some(index)))
                .collect();
            if arguments[..] == function.generics[..] {
                return Some(body);
            }
        }
        self.program.missing.push(Missing {
            function: function.function,
            generics: function.generics.clone(),
            span: self.instances[index].span,
            name: self.name(function),
        });
        None
    }

    /// The body of a method of a trait for a reference, which no impl is written for: it calls the method on what
    /// the reference refers to. Typeck lets this be only for the reference traits, whose methods take `&this`.
    fn through_reference(&mut self, index: usize, function: &FunctionRef) -> Option<Body> {
        let (&this, own) = function.generics.split_last()?;
        let Type::Reference { inner, .. } = *self.program.types.get(this) else {
            return None;
        };
        let parent = self
            .crates
            .definition(function.function)
            .and_then(|method| method.parent())?;
        // the `Right` of `PartialEq` is the reference too
        if function.default.is_some()
            // a generated `eq` compares a `&T` child through this too
            || !(self.reference_traits.contains(&parent) || Some(parent) == self.partial_eq)
            || own.iter().any(|&argument| argument != this)
        {
            return None;
        }
        let source = self.source(function.function.krate())?;
        let Some(Item::Function(signature)) = source.thir.item(function.function) else {
            return None;
        };
        let table = source.thir.types();
        let span = self.instances[index].span;
        let parameters: Vec<_> = signature
            .parameters
            .iter()
            .map(|parameter| {
                self.translate(table, parameter.r#type, &function.generics, Some(index))
            })
            .collect();
        let return_type = self.translate(
            table,
            signature.return_type,
            &function.generics,
            Some(index),
        );
        let receiver = self.program.types.intern(Type::Reference {
            mutable: Mutable::Immut,
            inner: this,
        });
        // another `&This` is read through like `this`
        let passed: Vec<_> = parameters
            .into_iter()
            .map(|r#type| (r#type, r#type == receiver))
            .collect();
        let target = FunctionRef {
            function: function.function,
            generics: function.generics.iter().map(|_| inner).collect(),
            default: None,
            callee: Default::default(),
        };
        Some(Body::forwarding(
            return_type,
            receiver,
            &passed,
            target,
            span,
        ))
    }

    /// The `fmt` of an enum `as &str`, which no impl is written for: it writes the value of the variant, as
    /// the `Display` of `str` does. Typeck lets an enum be `Display` without an impl only for these.
    fn prints_value(&mut self, index: usize, function: &FunctionRef) -> Option<Body> {
        let (&this, own) = function.generics.split_last()?;
        let Type::Named { def, .. } = *self.program.types.get(this) else {
            return None;
        };
        if function.default.is_some() || !own.is_empty() {
            return None;
        }
        let of_enum = self.source(def.krate())?;
        let Some(Item::Enum(enumeration)) = of_enum.thir.item(def) else {
            return None;
        };
        let values = enumeration.values.as_ref()?;
        let table = of_enum.thir.types();
        let text_type = self.translate(table, values.r#type, &[], Some(index));
        let Type::Reference { inner: text, .. } = *self.program.types.get(text_type) else {
            return None;
        };
        let source = self.source(function.function.krate())?;
        let Some(Item::Function(signature)) = source.thir.item(function.function) else {
            return None;
        };
        let table = source.thir.types();
        let [formatter] = &*signature.parameters else {
            return None;
        };
        let formatter = self.translate(table, formatter.r#type, &[this], Some(index));
        let return_type = self.translate(table, signature.return_type, &[this], Some(index));
        let receiver = self.program.types.intern(Type::Reference {
            mutable: Mutable::Immut,
            inner: this,
        });
        let texts = values
            .literals
            .iter()
            .map(|literal| Constant {
                kind: ConstantKind::Literal(literal.clone()),
                r#type: text_type,
            })
            .collect();
        let tag_type = self
            .program
            .types
            .intern(Type::Primitive(InternalType::U32));
        let target = FunctionRef {
            function: function.function,
            generics: Box::new([text]),
            default: None,
            callee: Default::default(),
        };
        Some(Body::printing(
            return_type,
            receiver,
            formatter,
            texts,
            tag_type,
            target,
            self.instances[index].span,
        ))
    }

    /// Whether `callee` is a method of a trait called on an object of it.
    fn through_object(&self, callee: &FunctionRef) -> bool {
        let of_object = callee
            .generics
            .last()
            .is_some_and(|this| matches!(self.program.types.get(*this), Type::Dyn { .. }));
        let parent = self
            .crates
            .definition(callee.function)
            .and_then(|method| self.crates.definition(method.parent()?));
        // a default value of a parameter is a body like any other
        callee.default.is_none()
            && of_object
            && parent.is_some_and(|parent| parent.kind() == DefKind::Trait)
    }

    /// A table for each type that `body` makes an object of, and the methods it names.
    fn vtables(&mut self, body: &Body, index: usize) {
        for value in body.rvalues() {
            let Rvalue::Unsize {
                from,
                r#type,
                methods,
                ..
            } = value
            else {
                continue;
            };
            let Type::Reference { inner: object, .. } = self.program.types.get(*r#type) else {
                continue;
            };
            let (concrete, object) = (*from, *object);
            // an object that is upcast keeps its table, which has all the methods of the supertrait
            if matches!(self.program.types.get(concrete), Type::Dyn { .. })
                || self.program.vtable_of(concrete, object).is_some()
            {
                continue;
            }
            let span = self.instances[index].span;
            let methods = methods
                .iter()
                .map(|&method| {
                    let declared = FunctionRef {
                        function: method,
                        generics: Box::new([concrete]),
                        default: None,
                        callee: Default::default(),
                    };
                    let run = self.implemented(&declared).unwrap_or(declared);
                    self.function(run.clone(), Some(index), span);
                    (method, run)
                })
                .collect();
            self.program.vtables.push(VTable {
                concrete,
                object,
                methods,
            });
        }
    }

    /// The body of the closure that a call of a value runs: the last type argument is the type of the closure.
    fn closure_of(&self, callee: &FunctionRef) -> Option<FunctionRef> {
        let Callee::Value(passed) = callee.callee else {
            return None;
        };
        match self.program.types.get(*callee.generics.last()?) {
            Type::Named { def, arguments } => Some(FunctionRef {
                function: *def,
                generics: arguments.iter().copied().collect(),
                default: None,
                callee: match self.closure_kind(*def) {
                    // it is taken by reference and handed over by value
                    Some(kind) if passed == CallKind::FnOnce && kind != CallKind::FnOnce => {
                        Callee::Shim
                    }
                    _ => Callee::Named,
                },
            }),
            _ => None,
        }
    }

    fn closure_kind(&self, def: DefId) -> Option<CallKind> {
        match self.source(def.krate())?.thir.item(def)? {
            Item::Closure(closure) => Some(closure.kind),
            _ => None,
        }
    }

    /// The method of an impl that a call of a trait's method runs: that of the impl for `This`, the last of
    /// the type arguments. `None` when `callee` is no method of a trait, or the impl has its default.
    fn implemented(&mut self, callee: &FunctionRef) -> Option<FunctionRef> {
        if callee.default.is_some() {
            return None;
        }
        let sources = self.sources;
        for source in sources {
            for implementation in source.thir.implementations() {
                let Some(&(_, written)) = implementation
                    .methods
                    .iter()
                    .find(|(method, _)| *method == callee.function)
                else {
                    continue;
                };
                // the type arguments are those of the method itself, then `This`, then those of a generic trait
                let of_trait: &[TypeId] = implementation
                    .trait_arguments
                    .iter()
                    .find(|(method, _)| *method == callee.function)
                    .map_or(&[], |(_, arguments)| arguments);
                let at = callee.generics.len().checked_sub(of_trait.len() + 1)?;
                let (own, rest) = callee.generics.split_at(at);
                let (this, asked) = rest.split_first()?;
                let mut found = vec![None; implementation.parameters];
                let table = source.thir.types();
                if !self.matches(table, implementation.receiver, *this, &mut found)
                    || !of_trait
                        .iter()
                        .zip(asked)
                        .all(|(&pattern, &asked)| self.matches(table, pattern, asked, &mut found))
                {
                    continue;
                }
                let generics = found
                    .into_iter()
                    .map(|argument| argument.unwrap_or(TypeId::ERROR))
                    .chain(own.iter().copied())
                    .collect();
                return Some(FunctionRef {
                    function: written,
                    generics,
                    default: None,
                    callee: Default::default(),
                });
            }
        }
        None
    }

    /// The type that the impl for `base` gives for the associated type `associated`.
    fn associated(&mut self, base: TypeId, associated: DefId, parent: Option<usize>) -> TypeId {
        if let Type::Dyn {
            associated: fixed, ..
        } = self.program.types.get(base)
        {
            let fixed = fixed.iter().find(|(it, _)| *it == associated);
            return fixed.map_or(TypeId::ERROR, |(_, given)| *given);
        }
        let sources = self.sources;
        for source in sources {
            for implementation in source.thir.implementations() {
                let Some(&(_, given)) = implementation
                    .associated_types
                    .iter()
                    .find(|(declared, _)| *declared == associated)
                else {
                    continue;
                };
                let mut found = vec![None; implementation.parameters];
                let table = source.thir.types();
                if !self.matches(table, implementation.receiver, base, &mut found) {
                    continue;
                }
                let generics: Vec<_> = found
                    .into_iter()
                    .map(|argument| argument.unwrap_or(TypeId::ERROR))
                    .collect();
                return self.translate(table, given, &generics, parent);
            }
        }
        TypeId::ERROR
    }

    /// Whether `concrete`, a type of the program, is an instance of `pattern` of `table`, and what each type
    /// parameter of the pattern stands for then.
    fn matches(
        &mut self,
        table: &TypeTable,
        pattern: TypeId,
        concrete: TypeId,
        found: &mut [Option<TypeId>],
    ) -> bool {
        let mut all = |mono: &mut Self, patterns: &[TypeId], types: &[TypeId]| {
            patterns.len() == types.len()
                && patterns
                    .iter()
                    .zip(types)
                    .all(|(pattern, r#type)| mono.matches(table, *pattern, *r#type, found))
        };
        let found_type = self.program.types.get(concrete).clone();
        match (table.get(pattern), &found_type) {
            (Type::Parameter { index, .. }, _) => match found.get_mut(*index as usize) {
                Some(slot) => *slot.get_or_insert(concrete) == concrete,
                None => false,
            },
            (Type::Primitive(left), Type::Primitive(right)) => left == right,
            (
                Type::Named { def, arguments },
                Type::Named {
                    def: other,
                    arguments: others,
                },
            ) => def == other && all(self, arguments, others),
            (
                Type::Reference { mutable, inner },
                Type::Reference {
                    mutable: other,
                    inner: target,
                },
            ) => mutable == other && all(self, &[*inner], &[*target]),
            (Type::Pointer(inner), Type::Pointer(target)) => all(self, &[*inner], &[*target]),
            (Type::Tuple(items), Type::Tuple(others)) => all(self, items, others),
            (
                Type::Dyn {
                    r#trait,
                    associated,
                },
                Type::Dyn {
                    r#trait: other,
                    associated: others,
                },
            ) => {
                let types: Vec<_> = associated.iter().map(|(_, it)| *it).collect();
                let other_types: Vec<_> = others.iter().map(|(_, it)| *it).collect();
                r#trait == other && all(self, &types, &other_types)
            }
            (
                Type::Array { kind, element },
                Type::Array {
                    kind: other,
                    element: target,
                },
            ) => kind == other && all(self, &[*element], &[*target]),
            // `[N]T` against an array of some length, which `N` stands for then
            (
                Type::Counted { length, element },
                &Type::Array {
                    kind: ArrayKind::Fixed(count),
                    element: target,
                },
            ) => {
                let count = self.program.types.intern(Type::Length(count));
                self.matches(table, *length, count, found)
                    && self.matches(table, *element, target, found)
            }
            _ => false,
        }
    }

    /// What `def` with `arguments` holds, read from the crate that declares it.
    fn shape(&mut self, index: usize, def: DefId, arguments: Box<[TypeId]>) {
        let Some(source) = self.source(def.krate()) else {
            return;
        };
        let table = source.thir.types();
        let shape = match source.thir.shape(def) {
            Some(Item::Struct(structure) | Item::Closure(Closure { structure, .. })) => {
                Shape::Struct(
                    structure
                        .fields
                        .iter()
                        .map(|field| self.translate(table, field.r#type, &arguments, Some(index)))
                        .collect(),
                )
            }
            Some(Item::Enum(enumeration)) => {
                if let Some(tag) = enumeration.tag {
                    self.program.tags.insert(def, tag);
                }
                Shape::Enum(
                    enumeration
                        .variants
                        .iter()
                        .map(|variant| {
                            variant
                                .fields
                                .iter()
                                .map(|field| {
                                    self.translate(table, field.r#type, &arguments, Some(index))
                                })
                                .collect()
                        })
                        .collect(),
                )
            }
            Some(Item::Alias(alias)) => {
                Shape::Distinct(self.translate(table, alias.r#type, &arguments, Some(index)))
            }
            _ => return,
        };
        self.program.shapes.insert((def, arguments), shape);
    }

    /// `r#type` of `table` as a type of the program, with `generics` in the place of the type parameters.
    fn translate(
        &mut self,
        table: &TypeTable,
        r#type: TypeId,
        generics: &[TypeId],
        parent: Option<usize>,
    ) -> TypeId {
        let part =
            |builder: &mut Self, part: TypeId| builder.translate(table, part, generics, parent);
        let translated = match table.get(r#type) {
            Type::Parameter { index, .. } => {
                return generics
                    .get(*index as usize)
                    .copied()
                    .unwrap_or(TypeId::ERROR);
            }
            Type::Associated { base, associated } => {
                let base = part(self, *base);
                return self.associated(base, *associated, parent);
            }
            // a program has no limits left: only what makes a value of one asks for them
            Type::Primitive(primitive)
            | Type::Limited {
                base: primitive, ..
            } => Type::Primitive(*primitive),
            Type::Error => Type::Error,
            Type::Length(length) => Type::Length(*length),
            Type::Counted { length, element } => Type::Counted {
                length: part(self, *length),
                element: part(self, *element),
            },
            Type::Named { def, arguments } => {
                let arguments: Vec<_> = arguments
                    .iter()
                    .map(|argument| part(self, *argument))
                    .collect();
                self.nominal(*def, arguments.clone().into(), parent);
                Type::Named {
                    def: *def,
                    arguments: Arr::from_vec(arguments),
                }
            }
            Type::Reference { mutable, inner } => Type::Reference {
                mutable: *mutable,
                inner: part(self, *inner),
            },
            Type::Pointer(inner) => Type::Pointer(part(self, *inner)),
            Type::Tuple(items) => Type::Tuple(Arr::from_vec(
                items.iter().map(|item| part(self, *item)).collect(),
            )),
            Type::Array { kind, element } => Type::Array {
                kind: *kind,
                element: part(self, *element),
            },
            Type::Opaque {
                function,
                arguments,
                ..
            } => {
                let arguments: Vec<_> = arguments.iter().map(|&it| part(self, it)).collect();
                return self.hidden(*function, &arguments, parent);
            }
            Type::Dyn {
                r#trait,
                associated,
            } => Type::Dyn {
                r#trait: *r#trait,
                associated: Arr::from_vec(
                    associated
                        .iter()
                        .map(|&(def, r#type)| (def, part(self, r#type)))
                        .collect(),
                ),
            },
        };
        self.program.types.intern(translated)
    }

    /// What `function`, whose result is `impl`, returns for `arguments`.
    fn hidden(&mut self, function: DefId, arguments: &[TypeId], parent: Option<usize>) -> TypeId {
        let Some(source) = self.source(function.krate()) else {
            return TypeId::ERROR;
        };
        match source.thir.hidden(function) {
            Some(hidden) => self.translate(source.thir.types(), hidden, arguments, parent),
            None => TypeId::ERROR,
        }
    }

    /// The instances that lead to the one at `index`, the first ones and the last.
    fn chain(&self, index: usize) -> Box<str> {
        const SHOWN: usize = 4;
        let mut chain = Vec::new();
        let mut next = Some(index);
        while let Some(index) = next {
            let instance = &self.instances[index];
            if let Wanted::Function(function) = &instance.wanted {
                chain.push(self.name(function));
            }
            next = instance.parent;
        }
        chain.reverse();
        if chain.len() > 2 * SHOWN {
            chain.splice(SHOWN..chain.len() - SHOWN, ["..".to_string()]);
        }
        chain.join(" -> ").into()
    }

    /// `grow<Wrap<int>>`
    fn name(&self, function: &FunctionRef) -> String {
        let mut name = self.crates.definition(function.function).map_or_else(
            || "<missing definition>".to_string(),
            |definition| definition.name().to_string(),
        );
        // a deep instance has a type too long to show
        if !function.generics.is_empty() {
            let mut writer = Writer::new();
            for (index, argument) in function.generics.iter().enumerate() {
                if index != 0 {
                    writer.write(", ");
                }
                thir::visualize::write_type(
                    &mut writer,
                    &self.program.types,
                    self.crates,
                    *argument,
                );
            }
            let mut arguments = writer.finish();
            if let Some((end, _)) = arguments.char_indices().nth(40) {
                arguments.truncate(end);
                arguments.push_str("..");
            }
            name = format!("{name}<{arguments}>");
        }
        name
    }
}
