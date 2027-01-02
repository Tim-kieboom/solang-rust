//! Typed bodies: every expression and local has its type.

use std::collections::{HashMap, HashSet};

use ast::{BinaryOperatorKind, Mutable, RangeKind, UnaryOperatorKind};
use collect::DefId;
use utils::{
    collections::{array::Arr, id_arena::IdArena},
    impl_sol_ids,
    span::Span,
};
use vocab::{Ident, Literal};

use crate::TypeId;

impl_sol_ids!(ExpressionId, LocalId, PatternId, LoopId);

#[derive(Debug, Clone)]
pub struct Local {
    pub name: Ident,
    pub mutable: Mutable,
    /// declared with `const`
    pub constant: bool,
    pub r#type: TypeId,
    /// where the name is declared; of no file for a local the compiler made
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Expression {
    pub kind: ExpressionKind,
    pub r#type: TypeId,
    pub span: Span,
}

/// How an operator is done (pipeline plan, "Operators stay operators").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperatorResolution {
    /// on primitives, done by the compiler
    Builtin,
    /// through a trait impl (slice 2)
    TraitMethod(DefId),
    /// `a op= b` without an impl of `op=`: `a = a op b`, through the method of `op`
    AssignThrough(DefId),
}

/// A value given to a parameter or a field.
#[derive(Debug, Clone)]
pub struct Argument {
    /// which parameter or field, by its position in the declaration
    pub index: usize,
    pub name: Ident,
    pub value: ExpressionId,
}

/// The variant whose payload is the value of a `?`.
#[derive(Debug, Clone)]
pub struct TryPayload {
    pub variant: usize,
    pub name: Ident,
}

/// A variant that `?` returns early with.
#[derive(Debug, Clone)]
pub struct TryExit {
    pub name: Ident,
    /// how many fields it has
    pub fields: usize,
    /// its position in the enum of the value
    pub from: usize,
    /// the position of the variant of that name in the enum the function returns
    pub to: usize,
    /// how the payload becomes that of the returned variant, when their types differ
    pub through: Option<Conversion>,
}

/// The cast an exit of `?` puts its payload through (GRAMMAR 5.15).
#[derive(Debug, Clone)]
pub struct Conversion {
    /// what the payload becomes
    pub r#type: TypeId,
    pub by: ConversionBy,
}

#[derive(Debug, Clone)]
pub enum ConversionBy {
    /// a cast that is written for the type
    Cast(DefId),
    /// the variant of the type whose payload says `#[from]`
    Variant { at: usize, name: Ident },
}

/// Where the fields a struct literal does not list come from.
#[derive(Debug, Clone, Copy)]
pub enum StructBase {
    /// `..`: their declared defaults
    Defaults,
    /// `..value`
    Value(ExpressionId),
}

/// A `for`, which its `break` and `continue` name by id.
#[derive(Debug, Clone)]
pub struct Loop {
    pub label: Option<Ident>,
}

/// `pattern if guard => body`
#[derive(Debug, Clone, Copy)]
pub struct Arm {
    pub pattern: PatternId,
    pub guard: Option<ExpressionId>,
    pub body: ExpressionId,
}

#[derive(Debug, Clone)]
pub struct Pattern {
    pub kind: PatternKind,
    /// the type of the value it tests, without the references it is matched through
    pub r#type: TypeId,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum PatternKind {
    /// `_`
    Wild,
    /// `name` and `name @ sub`; the type of the local says whether it binds a reference
    Binding {
        local: LocalId,
        sub: Option<PatternId>,
    },
    Literal(Literal),
    Range {
        start: Option<Literal>,
        end: Option<Literal>,
        kind: RangeKind,
    },
    Or(Arr<PatternId>),
    /// a variant of an enum, with the patterns of the fields that are tested or bound
    Variant {
        variant: usize,
        name: Ident,
        fields: Arr<(usize, PatternId)>,
    },
    /// `(a, b)`, one pattern for each part
    Tuple(Arr<PatternId>),
    /// what the value, a reference held by what is matched, refers to
    Deref(PatternId),
    /// the pattern could not be typed; its fault is already reported
    Error,
}

#[derive(Debug, Clone)]
pub enum ExpressionKind {
    /// `T.tryFrom(x)` between numbers, of the type `?T`: `None` where `T` cannot hold exactly `x`
    TryCast {
        operand: ExpressionId,
        /// between an integer and a float: what the float of the two is below when the integer can hold it, a
        /// power of two. Above, converting there and back can give the same number although it does not fit.
        below: Option<f64>,
    },
    /// `T.tryFrom(x)` of a limited type, of the type `?T`: `None` where `x` is not from `low` to `high`
    TryLimit {
        operand: ExpressionId,
        low: i128,
        high: i128,
    },
    /// `()`
    Unit,
    /// `_` as the target of an assignment
    Discard,
    Literal(Literal),
    Local(LocalId),
    This,
    /// the value of a `const` of a package, which has a body of its own that takes nothing
    Constant(DefId),
    /// every variant of an enum without payloads, as many as there are, in static memory (GRAMMAR 2.7)
    Variants(usize),
    Unary {
        operator: UnaryOperatorKind,
        operand: ExpressionId,
        resolution: OperatorResolution,
    },
    Binary {
        operator: BinaryOperatorKind,
        left: ExpressionId,
        right: ExpressionId,
        resolution: OperatorResolution,
    },
    Assign {
        left: ExpressionId,
        right: ExpressionId,
    },
    AssignOperator {
        operator: BinaryOperatorKind,
        left: ExpressionId,
        right: ExpressionId,
        resolution: OperatorResolution,
    },
    Block {
        statements: Arr<Statement>,
        tail: Option<ExpressionId>,
    },
    /// A function, associated function or method. A method takes `receiver` as its `this`, adjusted to what
    /// it takes. The arguments are in the order they are written; a parameter without one takes its default.
    Call {
        function: DefId,
        /// what each type parameter of the function stands for in this call
        generics: Arr<TypeId>,
        receiver: Option<ExpressionId>,
        arguments: Arr<Argument>,
    },
    /// `[a, b]`, a `[N]T`
    Array(Arr<ExpressionId>),
    /// `(a, b)`
    Tuple(Arr<ExpressionId>),
    /// a struct literal, the fields in the order they are written
    /// `f(..)` where `f` is a closure or a parameter with a `Fn(..)` bound. `callee` is the closure itself,
    /// which `kind` says how it is passed.
    CallValue {
        kind: crate::CallKind,
        callee: ExpressionId,
        arguments: Arr<Argument>,
    },
    Struct {
        r#struct: DefId,
        fields: Arr<Argument>,
        base: Option<StructBase>,
    },
    Field {
        target: ExpressionId,
        index: usize,
        name: Ident,
    },
    /// `&value` and `&mut value`
    Reference {
        mutable: Mutable,
        operand: ExpressionId,
    },
    /// the value a reference points to
    Dereference(ExpressionId),
    /// `T.(value)` that loses nothing; `T` is the type of the expression
    Cast(ExpressionId),
    /// a reference made a reference to a trait object, which is the type of the node
    Unsize {
        operand: ExpressionId,
        /// the methods the object has, whose table a program needs for the type of `operand`
        methods: Arr<DefId>,
    },
    /// `slice.len()`, the builtin length of a slice
    Length(ExpressionId),
    /// `sizeOf<T>()`: the bytes a value of this type takes, known once `T` is one type
    SizeOf(TypeId),
    /// `forget(value)`: the value is taken and never dropped
    Forget(ExpressionId),
    /// the reference `value`, made from a pointer, which borrows what `anchor` does (GRAMMAR 5.31)
    Anchored {
        value: ExpressionId,
        anchor: ExpressionId,
    },
    Return(Option<ExpressionId>),
    If {
        condition: ExpressionId,
        then: ExpressionId,
        otherwise: Option<ExpressionId>,
    },
    /// the one loop; `for cond` is written with it, an `if` and a `break`
    Loop {
        id: LoopId,
        body: ExpressionId,
        /// what runs when a limited loop wanted more rounds, outside the loop
        otherwise: Option<ExpressionId>,
    },
    /// leaves the loop for its `otherwise`
    Overrun {
        target: LoopId,
    },
    Break {
        target: LoopId,
        value: Option<ExpressionId>,
    },
    Continue {
        target: LoopId,
    },
    Match {
        scrutinee: ExpressionId,
        arms: Arr<Arm>,
    },
    /// a value of a variant; the enum is the type of the node
    Variant {
        variant: usize,
        name: Ident,
        fields: Arr<Argument>,
    },
    /// `value is pattern`, `value is not pattern`
    Is {
        value: ExpressionId,
        pattern: PatternId,
        kind: ast::IsKind,
    },
    /// `value?`: the payload of the variant `success`, and for each other one the function returns the variant
    /// of its own enum given in `exits`
    Try {
        value: ExpressionId,
        success: TryPayload,
        exits: Arr<TryExit>,
    },
    /// the expression could not be typed; its fault is already reported
    Error,
}

#[derive(Debug, Clone, Copy)]
pub enum Statement {
    /// `local` is `None` for `_ :=`
    Let {
        local: Option<LocalId>,
        initializer: ExpressionId,
    },
    Expression(ExpressionId),
}

#[derive(Debug, Clone, Default)]
pub struct Body {
    locals: IdArena<LocalId, Local>,
    expressions: IdArena<ExpressionId, Expression>,
    patterns: IdArena<PatternId, Pattern>,
    loops: IdArena<LoopId, Loop>,
    /// the locals that the parameters are, in order
    parameters: Vec<LocalId>,
    /// the value of the body; `None` until it is finished
    value: Option<ExpressionId>,
    /// where the result type is written, for a fault of what leaves the body
    result_written: Option<Span>,
    /// the types of the body whose values are moved, not being `AutoClone` where the body is
    moved: HashSet<TypeId>,
    /// those of the moved ones that may run something when they are dropped
    dropped: HashSet<TypeId>,
    /// those with an impl of `Drop`, which nothing is moved out of
    owning: HashSet<TypeId>,
    /// by the value a struct update takes its other fields from: the fields that are moved out of it
    moved_fields: HashMap<ExpressionId, HashSet<usize>>,
}

impl Body {
    pub fn set_result_written(&mut self, span: Option<Span>) {
        self.result_written = span;
    }

    pub fn result_written(&self) -> Option<Span> {
        self.result_written
    }

    pub fn is_moved(&self, r#type: TypeId) -> bool {
        self.moved.contains(&r#type)
    }

    pub fn set_moved(&mut self, moved: HashSet<TypeId>) {
        self.moved = moved;
    }

    pub fn is_dropped(&self, r#type: TypeId) -> bool {
        self.dropped.contains(&r#type)
    }

    pub fn is_owning(&self, r#type: TypeId) -> bool {
        self.owning.contains(&r#type)
    }

    pub fn set_drops(&mut self, dropped: HashSet<TypeId>, owning: HashSet<TypeId>) {
        self.dropped = dropped;
        self.owning = owning;
    }

    pub fn is_moved_field(&self, base: ExpressionId, field: usize) -> bool {
        self.moved_fields
            .get(&base)
            .is_some_and(|fields| fields.contains(&field))
    }

    /// Adds a type that is only made once the body is checked, such as that of a closure.
    pub fn add_moved(&mut self, r#type: TypeId, dropped: bool) {
        self.moved.insert(r#type);
        if dropped {
            self.dropped.insert(r#type);
        }
    }

    pub fn set_moved_fields(&mut self, base: ExpressionId, fields: HashSet<usize>) {
        self.moved_fields.insert(base, fields);
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn local(&self, id: LocalId) -> &Local {
        self.locals.force_get(id)
    }

    /// Every local of the body, the parameters among them.
    pub fn locals(&self) -> impl Iterator<Item = &Local> {
        self.locals.iter().map(|(_, local)| local)
    }

    pub fn expression(&self, id: ExpressionId) -> &Expression {
        self.expressions.force_get(id)
    }

    /// Every expression of the body, in the order they were typed.
    pub fn expressions(&self) -> impl Iterator<Item = &Expression> {
        self.expressions.iter().map(|(_, expression)| expression)
    }

    pub fn pattern(&self, id: PatternId) -> &Pattern {
        self.patterns.force_get(id)
    }

    pub fn r#loop(&self, id: LoopId) -> &Loop {
        self.loops.force_get(id)
    }

    pub fn parameters(&self) -> &[LocalId] {
        &self.parameters
    }

    pub fn value(&self) -> Option<ExpressionId> {
        self.value
    }

    pub fn alloc_local(&mut self, local: Local) -> LocalId {
        self.locals.alloc(local)
    }

    pub fn add_parameter(&mut self, local: LocalId) {
        self.parameters.push(local);
    }

    pub fn alloc_expression(&mut self, expression: Expression) -> ExpressionId {
        self.expressions.alloc(expression)
    }

    pub fn alloc_pattern(&mut self, pattern: Pattern) -> PatternId {
        self.patterns.alloc(pattern)
    }

    pub fn alloc_loop(&mut self, r#loop: Loop) -> LoopId {
        self.loops.alloc(r#loop)
    }

    pub fn set_pattern_type(&mut self, id: PatternId, r#type: TypeId) {
        self.patterns.force_get_mut(id).r#type = r#type;
    }

    /// The types of locals, patterns and expressions are only known once the whole body is checked.
    pub fn set_local_type(&mut self, id: LocalId, r#type: TypeId) {
        self.locals.force_get_mut(id).r#type = r#type;
    }

    pub fn set_expression_type(&mut self, id: ExpressionId, r#type: TypeId) {
        self.expressions.force_get_mut(id).r#type = r#type;
    }

    /// Writes what the node at `id` is, when that is only known after the nodes around it.
    pub fn set_expression_kind(&mut self, id: ExpressionId, kind: ExpressionKind) {
        self.expressions.force_get_mut(id).kind = kind;
    }

    /// Writes what each type parameter of the function stands for into the call at `id`.
    pub fn set_call_generics(&mut self, id: ExpressionId, arguments: Arr<TypeId>) {
        if let ExpressionKind::Call { generics, .. } = &mut self.expressions.force_get_mut(id).kind
        {
            *generics = arguments;
        }
    }

    /// Changes what the dereference at `id` reads through.
    pub fn set_dereferenced(&mut self, id: ExpressionId, operand: ExpressionId) {
        if let ExpressionKind::Dereference(it) = &mut self.expressions.force_get_mut(id).kind {
            *it = operand;
        }
    }

    pub fn set_value(&mut self, value: ExpressionId) {
        self.value = Some(value);
    }
}
