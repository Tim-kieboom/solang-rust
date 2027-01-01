//! Expressions. HIR is the AST with names resolved and the sugar taken out: `for`, `while`, `?`, `x.copy`,
//! labelled blocks and generators are written with the nodes below. Operators stay operators (typeck picks the
//! implementation). Everything that is a body of its own (a closure) is held by [`BodyId`].

use ast::{
    Asyncness, BinaryOperatorKind, IsKind, Mutable, RangeKind, SpawnKind, TaskKind,
    UnaryOperatorKind, VariantMode,
};
use collect::DefId;
use utils::{collections::array::Arr, span::Span};
use vocab::{Ident, Literal};

use crate::{BodyId, ExpressionId, LabelId, LocalId, Origin, Path, PatternId, Type};

#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub kind: ExpressionKind,
    pub span: Span,
    pub origin: Origin,
}

/// The calls a variant block stands for when its path names a function (GRAMMAR 5.8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shorthand {
    /// `path(it)`
    pub applied: ExpressionId,
    /// `path()`, for a variant without payload
    pub alone: ExpressionId,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Otherwise {
    /// `it`, for a loop over items
    pub binding: Option<LocalId>,
    pub body: ExpressionId,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    /// `()`
    Unit,
    /// `_` as the target of an assignment
    Discard,
    Literal(Literal),
    /// a name: a local, a definition, a capture
    Path(Path),
    Unary {
        operator: UnaryOperatorKind,
        operand: ExpressionId,
    },
    Binary {
        operator: BinaryOperatorKind,
        left: ExpressionId,
        right: ExpressionId,
    },
    /// `left = right`
    Assign {
        left: ExpressionId,
        right: ExpressionId,
    },
    /// `left += right`: kept apart from `left = left + right` so the place is evaluated once
    AssignOperator {
        operator: BinaryOperatorKind,
        left: ExpressionId,
        right: ExpressionId,
    },
    /// `f(x)`, `Data(text:, ..)`: the callee is any expression, usually a path
    Call {
        callee: ExpressionId,
        arguments: Arr<Argument>,
    },
    /// `(a.run)(x)`: a call of what `callee` gives, never of a method
    CallValue {
        callee: ExpressionId,
        arguments: Arr<Argument>,
    },
    /// `receiver.name<T>(arguments)`
    MethodCall {
        receiver: ExpressionId,
        name: Ident,
        generics: Arr<Type>,
        arguments: Arr<Argument>,
    },
    Field {
        target: ExpressionId,
        name: Ident,
    },
    Index {
        target: ExpressionId,
        index: ExpressionId,
    },
    /// `{ statements; tail }`, with the label `break 'name` leaves it by
    Block(Block),
    If {
        condition: ExpressionId,
        then: ExpressionId,
        otherwise: Option<ExpressionId>,
    },
    /// the one loop: `for { }`. `while` and `for .. in` are written with it, a `break` and a `match`.
    /// `const for name in start..end`: the body once per value, each copy with `local` as that value
    /// `X.type`
    TypeInfo(Type),
    /// `const for` over a list that reflection gives
    ConstForEach {
        local: Option<LocalId>,
        list: ExpressionId,
        body: ExpressionId,
    },
    ConstFor {
        /// `None` for `_`
        local: Option<LocalId>,
        start: ExpressionId,
        end: ExpressionId,
        kind: RangeKind,
        body: ExpressionId,
    },
    Loop {
        label: Option<LabelId>,
        body: ExpressionId,
        /// what a limited loop does when it wanted more rounds: it is outside the loop
        otherwise: Option<Otherwise>,
    },
    /// leaves the loop it is directly in for its `otherwise`, with what `it` is there
    Overrun(Option<ExpressionId>),
    Match {
        scrutinee: ExpressionId,
        arms: Arr<Arm>,
    },
    Break {
        label: Option<LabelId>,
        value: Option<ExpressionId>,
    },
    Continue {
        label: Option<LabelId>,
    },
    Return(Option<ExpressionId>),
    AddressOf {
        mutable: Mutable,
        operand: ExpressionId,
    },
    Dereference(ExpressionId),
    Range {
        start: Option<ExpressionId>,
        end: Option<ExpressionId>,
        kind: RangeKind,
    },
    /// `.Circle(3)`, `.Empty`: a variant whose enum comes from the expected type
    InferredVariant {
        name: Ident,
        arguments: Option<Arr<Argument>>,
    },
    /// `value.Variant{ x => .. }` and `value->Variant{ .. }`: one block of a variant chain (GRAMMAR 5.8)
    VariantAccess {
        value: ExpressionId,
        name: Ident,
        /// the local the payload is bound to (`it`, or the name before `=>`)
        binding: LocalId,
        body: ExpressionId,
        /// set when `body` is one bare path that may name a function, which is then applied to the payload
        shorthand: Option<Shorthand>,
        mode: VariantMode,
        /// whether `value` is the block before it in the chain: parentheses end one
        continues: bool,
    },
    /// `value.else{ .. }`: the end of a variant chain
    VariantElse {
        value: ExpressionId,
        body: ExpressionId,
        continues: bool,
    },
    /// `value is pattern`: not written with `match`, because the bindings flow into the `then` branch
    Is {
        value: ExpressionId,
        pattern: PatternId,
        kind: IsKind,
    },
    /// `int.('a')`, `int.()`
    /// `T.`: the cast of `T` as a function value
    CastFunction(Type),
    Cast {
        r#type: Type,
        value: Option<ExpressionId>,
    },
    Array(Arr<ExpressionId>),
    /// `[dyn]f64.[1.0, 2.0]`
    ArrayCast {
        r#type: Type,
        items: Arr<ExpressionId>,
    },
    /// `List.[for el in xs => f(el)]`: the generator closure goes to the array cast of the type
    FromGenerator {
        r#type: Type,
        generator: ExpressionId,
    },
    Closure(Closure),
    /// `[for i, el in xs => f(el)]`: the iteration of `source`; `item` is the generator closure that makes the
    /// item of each step (`None` for the shorthand `[for xs]`, whose items are the elements)
    Generator {
        source: ExpressionId,
        item: Option<ExpressionId>,
    },
    /// `(1, "a")`
    Tuple(Arr<ExpressionId>),
    /// `(id: 1, name: "a")`
    NamedTuple(Arr<FieldValue>),
    /// `value.await`
    Await(ExpressionId),
    /// `task { }` and `task.blocking { }`
    Task {
        kind: TaskKind,
        body: ExpressionId,
    },
    /// `spawn { }` and `spawn.parallel { }`
    Spawn {
        kind: SpawnKind,
        body: ExpressionId,
    },
    /// `sol { .. }` inside a gol function (gol only)
    SolBlock(ExpressionId),
    /// `unsafe { .. }`: the calls in its block may be of `unsafe` functions
    Unsafe(ExpressionId),
    /// a `const if`, `const for` or `const match` region, or a `const` block: evaluated at compile time
    /// (GRAMMAR 5.13). Typeck expands it into THIR.
    Const(ExpressionId),
    /// the expression did not lower; its fault is already reported
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub label: Option<LabelId>,
    pub statements: Arr<Statement>,
    /// the value of the block: the last expression when it has no `;`
    pub tail: Option<ExpressionId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StatementKind {
    /// `pattern := initializer`, `pattern T := initializer`, `mut pattern := initializer`
    Let {
        pattern: PatternId,
        r#type: Option<Type>,
        initializer: ExpressionId,
    },
    /// an expression statement; its value is dropped
    Expression(ExpressionId),
    /// A type, method or impl declared here: an item like those of a package, seen only in this block.
    Item(DefId),
    /// A function declared here, see [`Hir::nested`](crate::Hir).
    Function(crate::BodyId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Argument {
    pub name: Option<Ident>,
    pub value: ExpressionId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldValue {
    pub name: Ident,
    pub value: ExpressionId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arm {
    pub pattern: PatternId,
    pub guard: Option<ExpressionId>,
    pub body: ExpressionId,
    pub span: Span,
}

/// `Fn{ .. }` and a generator. The body is a body of its own; it reads the variables of the enclosing body
/// as [`Resolution::Capture`] (the index into `captures`).
#[derive(Debug, Clone, PartialEq)]
pub struct Closure {
    pub kind: ClosureKind,
    pub asyncness: Asyncness,
    pub captures: Arr<Capture>,
    /// the parameters, as the locals of the closure body; `Fn{it + 1}` has the one local `it`
    pub parameters: Arr<LocalId>,
    /// the written type of each parameter, in the order of `parameters`
    pub parameter_types: Arr<Option<Type>>,
    pub body: BodyId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClosureKind {
    Closure,
    /// the body of `[for .. => ..]`: an iteration that produces the items
    Generator,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Capture {
    pub source: CaptureSource,
    pub mode: CaptureMode,
}

/// Where the captured variable lives: a local of the enclosing body, or a capture of the enclosing closure
/// (a closure in a closure).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptureSource {
    Local(LocalId),
    Capture(u32),
    /// `this` of the method around the closure
    This,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptureMode {
    /// by reference, or by value for a `Copy` type: borrowck decides
    Inferred,
    /// `move Fn{..}`
    Move,
    /// `Fn{weak w => ..}` (gol only)
    Weak,
}

impl Expression {
    pub fn new(kind: ExpressionKind, span: Span) -> Self {
        Self {
            kind,
            span,
            origin: Origin::Source,
        }
    }

    pub fn desugared(kind: ExpressionKind, span: Span, origin: Origin) -> Self {
        Self { kind, span, origin }
    }

    pub fn error(span: Span) -> Self {
        Self::new(ExpressionKind::Error, span)
    }
}

impl Argument {
    pub fn positional(value: ExpressionId) -> Self {
        Self { name: None, value }
    }
}

impl Statement {
    pub fn new(kind: StatementKind, span: Span) -> Self {
        Self { kind, span }
    }
}
