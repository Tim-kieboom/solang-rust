//! Typeck: reads the HIR and emits the THIR (pipeline plan, "Where inference variables live: DECIDED"). So far
//! it gives every item its type and checks literals, locals and
//! operators in function bodies and constants. What it cannot type is a `NotYetSupported` fault.

mod auto_clone;
mod body;
mod borrowing;
mod checks;
mod drops;
mod enums;
mod fault;
mod implicit;
mod infer;
mod items;
mod lifetimes;
mod limited;
mod members;
mod objects;
mod opaque;
mod operators;
mod representation;
mod shapes;
mod traits;
mod types;

use std::cell::{Cell, OnceCell};
use std::collections::{HashMap, HashSet};

use ast::CrateId;
use collect::DefId;
use faults::Faultable;
use hir::{Hir, Item};
use resolve::{Attached, Crates};
use thir::{Thir, TypeId};
use utils::collections::array::Arr;
use utils::span::Span;
use vocab::Ident;
use vocab::{CType, Target};

pub use fault::{TypeFault, TypeFaultKind, TypeFaultTag};

/// The functions of `std.fmt` that an f-string is built with.
#[derive(Debug, Clone, Copy)]
pub struct FormatItems {
    pub start: DefId,
    pub text: DefId,
    pub display: DefId,
    pub debug: DefId,
    pub display_spec: DefId,
    pub debug_spec: DefId,
    pub done: DefId,
}

/// The functions of `std.collections` that a slice is indexed and looped over with.
#[derive(Debug, Clone, Copy)]
pub struct SliceItems {
    pub index: DefId,
    pub index_mut: DefId,
    /// `s[a..b]`, of a slice and of a `&str`
    pub range: DefId,
    pub range_mut: DefId,
    pub str_range: DefId,
    pub iter: DefId,
    pub iter_mut: DefId,
}

/// The definitions of `std` that typeck needs, which `std` marks with `#[lang(..)]`.
#[derive(Debug, Clone, Default)]
pub struct LanguageItems {
    /// the type of a string literal is a reference to it
    pub str: Option<DefId>,
    /// `Ptr<T>`, which C takes as a pointer and of which `Ptr<u8>` is made from a text
    pub ptr: Option<DefId>,
    /// `PtrMut<T>`, which can also be written through
    pub ptr_mut: Option<DefId>,
    /// `sizeOf<T>()`
    pub size_of: Option<DefId>,
    /// the struct that `[dyn]T` names
    pub dyn_array: Option<DefId>,
    /// `Cell` of `std.cell`, which is changed through a `&`
    pub cell: Option<DefId>,
    /// `Process` of `std.process`, which a test asks for by name (GRAMMAR 11.5)
    pub process: Option<DefId>,
    /// `Deref` and `DerefMut`, by which `*x` and fields and methods reach through a type
    pub deref: Option<DefId>,
    pub deref_mut: Option<DefId>,
    /// the struct that holds what a `[]T` does, whose cast `[]T.(list)` calls
    pub fixed_array: Option<DefId>,
    /// `Option`, which `?T` is
    pub option: Option<DefId>,
    /// `Res`
    pub result: Option<DefId>,
    /// the structs that `a..b` and `a..=b` make
    pub range: Option<DefId>,
    pub range_inclusive: Option<DefId>,
    pub range_full: Option<DefId>,
    pub slice: Option<SliceItems>,
    /// `Iterator`, whose `next` a `for` loop calls
    pub iterator: Option<DefId>,
    /// what a `for` loop asks for the iterator of
    pub into_iterator: Option<DefId>,
    /// what `Iterator.enumerate` calls, which a `for` loop with an index loops over
    pub enumerate: Option<DefId>,
    /// `Map` of `std`, whose two names in a loop are its keys and values, as those of a `SortedMap`
    pub map: Option<DefId>,
    pub sorted_map: Option<DefId>,
    /// what a generator calls: without a body, with one, and with one that is given the index too
    pub gather: Option<DefId>,
    pub gather_each: Option<DefId>,
    pub gather_counted: Option<DefId>,
    /// what `join` calls, for texts that are owned, borrowed and borrowed twice
    pub join_texts: Option<DefId>,
    pub join_refs: Option<DefId>,
    pub join_ref_refs: Option<DefId>,
    /// what `sum` calls, for numbers and references to them
    pub sum_values: Option<DefId>,
    pub sum_refs: Option<DefId>,
    /// `Sized`, the bound every type parameter has
    pub sized: Option<DefId>,
    /// `AutoClone`: what has it is copied where the rest is moved
    pub auto_clone: Option<DefId>,
    /// `Drop`: what has it runs code when it goes away
    pub drop: Option<DefId>,
    /// `forget(value)`, which takes a value without dropping it
    pub forget: Option<DefId>,
    /// what `.copy` of a text calls, which makes an owned `str` of it
    pub copy_str: Option<DefId>,
    /// what `.copy` calls for a value that owns something
    pub copy_value: Option<DefId>,
    /// `Display`, which a reference has when what it refers to does
    pub display: Option<DefId>,
    /// `PartialEq`, which, like `Debug`, a reference has when what it refers to does
    pub partial_eq: Option<DefId>,
    /// the trait that feeds a value into a `Hasher`
    pub hash: Option<DefId>,
    /// the implicit traits whose attributes or structural types are more than data (GRAMMAR 5.14)
    pub clone: Option<DefId>,
    pub debug: Option<DefId>,
    /// `constPanic`, whose call the compiler makes (GRAMMAR 5.13)
    pub const_panic: Option<DefId>,
    /// the functions of `std.fmt` that an f-string is built with
    pub format: Option<FormatItems>,
    /// the `main` of the root package of the crate that is checked
    pub main: Option<DefId>,
    /// the types of `std.ffi` whose size depends on the target
    pub c_types: HashMap<DefId, CType>,
}

/// What names definitions and members: every crate, and what each crate that `krate` can see attached to
/// types that are not its own.
#[derive(Debug, Clone)]
pub struct Program<'a> {
    pub crates: &'a Crates,
    pub attached: Vec<&'a Attached>,
}

/// The name of the crate that may implement any trait for any type, and binds the operators.
const STANDARD_CRATE: &str = "std";

/// The values that were worked out at compile time; `None` for one that cannot be, which was said where it
/// was worked out. What is asked for and not here is put in the THIR to be worked out.
pub type ConstValues = HashMap<thir::ConstKey, Option<thir::ConstValue>>;

/// Types every item of `krate` for `target`. `hir_of` gives the HIR of a crate: this one, and the ones it uses, which are
/// read only as far as this crate asks.
pub fn check_crate<'a>(
    krate: CrateId,
    target: Target,
    language: LanguageItems,
    program: Program<'a>,
    hir_of: impl Fn(CrateId) -> Option<&'a Hir>,
    values: &'a ConstValues,
) -> Typed {
    let thir = Thir::new(krate);
    let Some(hir) = hir_of(krate) else {
        return Typed {
            thir,
            faults: Vec::new(),
            impls_visited: 0,
        };
    };
    let members: HashSet<DefId> = items::block_members(hir.items()).collect();
    let mut checked: Vec<&Item> = hir
        .items()
        .filter(|item| !members.contains(&item.def))
        .collect();
    // the order of the faults must not depend on a hash map
    checked.sort_by_key(|item| item.def);

    let mut checker = Checker::new(hir_of, target, language, program, thir, values);
    for item in checked {
        if let Some(typed) = checker.item_type(item) {
            checker.thir.insert(item.def, typed);
        }
    }
    checker.report_cycles();
    checker.lifetime_syntax(hir);
    checker.operator_bindings();
    checker.lang_markers();
    checker.main_result();
    checker.test_backends();
    checker.implicit_attributes(hir);
    checker.record_foreign_shapes();
    checker.typed()
}

/// Checks the instances of templates of the crate whose THIR `thir` is, each for its type arguments, which
/// are types of that THIR, and adds them to it.
pub fn check_instances<'a>(
    thir: Thir,
    target: Target,
    language: LanguageItems,
    program: Program<'a>,
    hir_of: impl Fn(CrateId) -> Option<&'a Hir>,
    values: &'a ConstValues,
    wanted: &[(DefId, Box<[TypeId]>)],
) -> Typed {
    let mut checker = Checker::new(hir_of, target, language, program, thir, values);
    for (def, arguments) in wanted {
        checker.instance_body(*def, arguments);
    }
    checker.record_foreign_shapes();
    checker.typed()
}

/// What [`check_crate`] and [`check_instances`] give.
#[derive(Debug)]
pub struct Typed {
    pub thir: Thir,
    pub faults: Vec<TypeFault>,
    /// the impls that trait queries looked at, each time one looked: a count that does not depend on the
    /// machine, for the benchmarks
    pub impls_visited: u64,
}

struct Checker<'a, F>
where
    F: Fn(CrateId) -> Option<&'a Hir>,
{
    hir_of: F,
    target: Target,
    language: LanguageItems,
    program: Program<'a>,
    /// what [`Checker::signature_of`] and [`Checker::structure_of`] worked out
    signatures: HashMap<DefId, Option<thir::Signature>>,
    /// the types of the constants that are used
    global_types: HashMap<DefId, TypeId>,
    values: &'a ConstValues,
    /// the expressions that were typed to be worked out: their type, `None` with a fault
    typed_queries: HashMap<thir::ConstKey, Option<TypeId>>,
    /// the constants whose values are being typed, the outermost first
    typing: Vec<DefId>,
    /// the constants whose types need each other
    cycles: Vec<Vec<DefId>>,
    structures: HashMap<DefId, Option<thir::Struct>>,
    /// what the `impl` result of each function asks of its type
    opaques: HashMap<DefId, thir::Bounds>,
    enumerations: HashMap<DefId, Option<thir::Enum>>,
    /// what is built: the typed items and the table their types are in
    thir: Thir,
    aliases: HashMap<DefId, types::AliasState>,
    /// the type parameters that can be named: those of the item that is typed, and of the impl around it
    scope: Vec<(DefId, Arr<Ident>)>,
    /// what the type parameters of the body that is typed are bounded by
    bounds: Arr<thir::Bounds>,
    /// how many associated types are being looked up inside one another
    normalizing: usize,
    /// the method each operator calls, read from `std` when one is first asked for
    operators: Option<HashMap<String, DefId>>,
    /// the type arguments of the instance of a template whose body is typed; empty for any other body
    instance: Vec<TypeId>,
    /// set by what can only be typed for each instance: the body that is typed is that of a template
    per_instance: bool,
    /// the traits that types are taken to have while their children are looked at
    assumed: Vec<(TypeId, DefId)>,
    faults: Vec<TypeFault>,
    /// the impls that trait queries looked at, each time one looked
    impls_visited: Cell<u64>,
    /// every impl, by trait and by method name, gathered when first asked for
    impl_index: OnceCell<traits::ImplIndex<'a>>,
    /// the type each impl is for, as [`Checker::implemented_type`] worked it out
    implemented: HashMap<DefId, TypeId>,
    /// what [`Checker::satisfies`] answered for a settled type, outside any assumption (N4)
    satisfied: HashMap<(TypeId, DefId), bool>,
    /// what [`Checker::needs_drop`] answered for a settled type (N4)
    drop_needed: HashMap<TypeId, bool>,
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(CrateId) -> Option<&'a Hir>,
{
    fn new(
        hir_of: F,
        target: Target,
        language: LanguageItems,
        program: Program<'a>,
        thir: Thir,
        values: &'a ConstValues,
    ) -> Self {
        let mut thir = thir;
        thir.set_dyn_array(language.dyn_array);
        thir.set_cell(language.cell);
        Self {
            hir_of,
            target,
            language,
            program,
            thir,
            signatures: HashMap::new(),
            global_types: HashMap::new(),
            values,
            typed_queries: HashMap::new(),
            typing: Vec::new(),
            cycles: Vec::new(),
            structures: HashMap::new(),
            opaques: HashMap::new(),
            enumerations: HashMap::new(),
            aliases: HashMap::new(),
            scope: Vec::new(),
            bounds: Arr::new(),
            normalizing: 0,
            operators: None,
            instance: Vec::new(),
            per_instance: false,
            assumed: Vec::new(),
            faults: Vec::new(),
            impls_visited: Cell::new(0),
            impl_index: OnceCell::new(),
            implemented: HashMap::new(),
            satisfied: HashMap::new(),
            drop_needed: HashMap::new(),
        }
    }

    fn typed(self) -> Typed {
        Typed {
            thir: self.thir,
            faults: self.faults,
            impls_visited: self.impls_visited.get(),
        }
    }

    /// The HIR of a definition of any crate.
    fn item_of(&self, def: DefId) -> Option<&'a Item> {
        (self.hir_of)(def.krate())?.item(def)
    }

    /// A body that lowered without faults, of the crate that is checked.
    fn body_of(&self, id: hir::BodyId) -> Option<&'a hir::Body> {
        (self.hir_of)(id.owner().krate())?
            .body(id)
            .filter(|body| !body.has_errors())
    }

    /// Runs `typed` with the type parameters of `scope`.
    fn with_parameters<T>(
        &mut self,
        scope: Vec<(DefId, Arr<Ident>)>,
        typed: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let outer = std::mem::replace(&mut self.scope, scope);
        let result = typed(self);
        self.scope = outer;
        result
    }

    fn report(&mut self, kind: TypeFaultKind, span: Span) {
        self.faults.push(TypeFault::new_error(kind, span));
    }

    /// Reports that `what` cannot be typed yet.
    fn unsupported<T>(&mut self, what: &str, span: Span) -> Option<T> {
        self.faults.push(TypeFault::new_error(
            TypeFaultKind::NotYetSupported { what: what.into() },
            span,
        ));
        None
    }

    /// The name of `def`, for a fault.
    fn name_of(&self, def: DefId) -> Box<str> {
        self.definition(def)
            .map_or_else(|| "<missing definition>".into(), |it| (&**it.name()).into())
    }

    /// `r#type` in sol syntax, for a message.
    fn type_name(&self, r#type: TypeId) -> String {
        let mut writer = utils::visualize::Writer::new();
        thir::visualize::write_type(&mut writer, self.thir.types(), self.program.crates, r#type);
        writer.finish()
    }

    /// [`Checker::unsupported`] where a type is wanted.
    fn unsupported_type(&mut self, what: &str, span: Span) -> TypeId {
        self.unsupported::<TypeId>(what, span)
            .unwrap_or(TypeId::ERROR)
    }
}
