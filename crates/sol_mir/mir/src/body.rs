//! A body: its locals and its basic blocks.

use std::collections::HashMap;

use ast::{BinaryOperatorKind, Mutable, UnaryOperatorKind};
use collect::DefId;
use thir::TypeId;
use utils::{
    collections::{array::Arr, id_arena::IdArena, vec_map::VecMapIndex},
    impl_sol_ids,
    span::Span,
};
use vocab::{Ident, Literal};

impl_sol_ids!(LocalId, BlockId);

#[derive(Debug, Clone)]
pub struct Local {
    /// what the source calls it; `None` for the return value and temporaries
    pub name: Option<Ident>,
    pub mutable: Mutable,
    pub r#type: TypeId,
    /// where it is declared, or the expression that needs it
    pub span: Span,
}

/// Memory a value is in: a local, then fields and dereferences from it.
#[derive(Debug, Clone)]
pub struct Place {
    pub local: LocalId,
    pub projections: Vec<Projection>,
}

impl Place {
    pub fn local(local: LocalId) -> Self {
        Self {
            local,
            projections: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Projection {
    Field {
        index: usize,
        name: Ident,
        owner: Owner,
    },
    /// what a `&`, `&mut`, `Ptr` or `PtrMut` points at
    Dereference,
    /// what a `*T` points at, which ends with it
    Owned,
    /// the field at `index` of a value that is the variant `name`
    Variant {
        variant: usize,
        name: Ident,
        index: usize,
        owner: Owner,
    },
}

/// Whether the value that a field is taken from has an impl of `Drop`: nothing is moved out of one that has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Plain,
    Drop,
}

/// A step into a value, to a part that can be moved on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Field(usize),
    /// what a `*T` owns
    Owned,
    /// the variant, and the field of it
    Variant(usize, usize),
}

/// A part of a value that a drop leaves alone, having been moved away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedPart {
    /// from the place that is dropped to the part; empty for all of it
    pub path: Box<[Step]>,
    pub when: MovedWhen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovedWhen {
    Always,
    /// only when this `bool`, which says that the part is there, is false
    Unless(LocalId),
}

#[derive(Debug, Clone)]
pub struct Constant {
    pub kind: ConstantKind,
    pub r#type: TypeId,
}

#[derive(Debug, Clone)]
pub enum ConstantKind {
    /// `()`
    Unit,
    Literal(Literal),
    /// a `&'static [..]E` of all the variants of `E`, which has this many and no payloads
    Variants(usize),
}

/// A value that is read.
#[derive(Debug, Clone)]
pub enum Operand {
    /// of an `AutoClone` type, or a bit copy read through a pointer
    Copy(Place),
    /// the place holds no value afterwards
    Move(Place),
    Constant(Constant),
}

impl Operand {
    /// The place that is read, for what is not a constant.
    pub fn place(&self) -> Option<&Place> {
        match self {
            Self::Copy(place) | Self::Move(place) => Some(place),
            Self::Constant(_) => None,
        }
    }

    fn map_types(&mut self, map: &mut impl FnMut(TypeId) -> TypeId) {
        if let Self::Constant(constant) = self {
            constant.r#type = map(constant.r#type);
        }
    }
}

/// How a value is computed. Operators are the built in ones: an operator of a trait is a call.
#[derive(Debug, Clone)]
pub enum Rvalue {
    Use(Operand),
    /// the bytes a value of this type takes
    SizeOf(TypeId),
    Unary {
        operator: UnaryOperatorKind,
        operand: Operand,
    },
    Binary {
        operator: BinaryOperatorKind,
        left: Operand,
        right: Operand,
    },
    /// whether `left operator right` overflows the type of its operands
    Overflows {
        operator: BinaryOperatorKind,
        left: Operand,
        right: Operand,
    },
    /// whether `-operand` overflows the type of `operand`
    NegationOverflows(Operand),
    /// the number of elements of a slice
    Length(Operand),
    /// `operand` as a value of `type`, which loses nothing
    Cast {
        operand: Operand,
        r#type: TypeId,
    },
    Reference {
        mutable: Mutable,
        place: Place,
    },
    /// `operand`, a reference to a `from`, as a value of the reference to a trait object `type`
    Unsize {
        operand: Operand,
        from: TypeId,
        r#type: TypeId,
        /// the methods the object has
        methods: Arr<DefId>,
    },
    /// the reference `value`, which borrows what `anchor` does rather than what it was made from
    Anchored {
        value: Operand,
        anchor: Operand,
    },
    /// a struct value, with its fields in declaration order
    /// which variant the value of an enum is, as a `u32`: its position in the declaration
    Tag(Place),
    /// a value of the variant `name` of the enum that is written
    Variant {
        variant: usize,
        name: Ident,
        fields: Arr<Operand>,
    },
    Aggregate {
        r#struct: DefId,
        fields: Arr<Operand>,
    },
    /// a tuple, its parts in order
    Tuple(Arr<Operand>),
    /// a `[N]T`, its elements in order
    Array(Arr<Operand>),
    /// `operand`, a reference to the `[N]T` of the type `array`, as a slice of its `N` elements
    ArraySlice {
        operand: Operand,
        array: TypeId,
    },
}

fn map_operands(operands: &mut Arr<Operand>, map: &mut impl FnMut(TypeId) -> TypeId) {
    let mut mapped: Vec<_> = operands.iter().cloned().collect();
    for operand in &mut mapped {
        operand.map_types(map);
    }
    *operands = Arr::from_vec(mapped);
}

impl Rvalue {
    fn map_types(&mut self, map: &mut impl FnMut(TypeId) -> TypeId) {
        match self {
            Self::Use(operand)
            | Self::Unary { operand, .. }
            | Self::NegationOverflows(operand)
            | Self::Length(operand) => operand.map_types(map),
            Self::Binary { left, right, .. } | Self::Overflows { left, right, .. } => {
                left.map_types(map);
                right.map_types(map);
            }
            Self::Cast { operand, r#type } => {
                operand.map_types(map);
                *r#type = map(*r#type);
            }
            Self::SizeOf(of) => *of = map(*of),
            Self::Tag(_) => {}
            Self::Aggregate { fields, .. }
            | Self::Variant { fields, .. }
            | Self::Array(fields)
            | Self::Tuple(fields) => {
                map_operands(fields, map);
            }
            Self::ArraySlice { operand, array } => {
                operand.map_types(map);
                *array = map(*array);
            }
            Self::Unsize {
                operand,
                from,
                r#type,
                ..
            } => {
                operand.map_types(map);
                *from = map(*from);
                *r#type = map(*r#type);
            }
            Self::Anchored { value, anchor } => {
                value.map_types(map);
                anchor.map_types(map);
            }
            Self::Reference { .. } => (),
        }
    }
}

#[derive(Debug, Clone)]
pub enum StatementKind {
    /// `place = value`
    Assign { place: Place, value: Rvalue },
    /// the local comes into being, without a value: the next write of it is its first
    StorageLive(LocalId),
    /// the local is gone, at the end of its scope or of the statement that needed it
    StorageDead(LocalId),
    /// the value is taken and never dropped
    Forget(Operand),
}

#[derive(Debug, Clone)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
    /// where the place that is written is named, for a fault of the write
    pub written: Span,
}

/// Where a panic goes from a terminator that can have one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unwind {
    /// on to the caller: there is nothing to clean up here
    Continue,
    Cleanup(BlockId),
}

/// What an [`TerminatorKind::Assert`] panics with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssertKind {
    Overflow,
    DivideByZero,
    ShiftOverflow,
}

/// What a call runs: a function with what each of its type parameters stands for, or one of its default
/// values.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FunctionRef {
    pub function: DefId,
    pub generics: Box<[TypeId]>,
    /// set when what runs is the default value of the parameter at this position, which takes the
    /// parameters before it
    pub default: Option<usize>,
    pub callee: Callee,
}

/// What a call runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Callee {
    /// the function that is named
    #[default]
    Named,
    /// the closure whose type is the last type argument, passed as the kind says: a generic body does not
    /// know which one that is, and `function` says nothing
    Value(thir::CallKind),
    /// the body of the closure `function` for a caller that passes it by value, though it is taken by
    /// reference
    Shim,
}

impl FunctionRef {
    /// A function without type parameters.
    pub fn plain(function: DefId) -> Self {
        Self {
            function,
            generics: Box::default(),
            default: None,
            callee: Callee::Named,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SwitchCase {
    pub value: Literal,
    pub target: BlockId,
}

#[derive(Debug, Clone)]
pub enum TerminatorKind {
    Goto(BlockId),
    Switch {
        value: Operand,
        /// the type of `value` and of the cases
        r#type: TypeId,
        cases: Arr<SwitchCase>,
        otherwise: BlockId,
    },
    Call {
        function: FunctionRef,
        arguments: Arr<Operand>,
        destination: Place,
        /// `None` when the function never returns
        target: Option<BlockId>,
        unwind: Unwind,
    },
    /// goes on when `condition` is `expected`, panics otherwise
    Assert {
        condition: Operand,
        expected: bool,
        kind: AssertKind,
        target: BlockId,
        unwind: Unwind,
    },
    /// drops what `place`, of the type `type`, holds: each value in it that has `Drop` or holds one
    Drop {
        place: Place,
        r#type: TypeId,
        /// filled in once it is known what is moved (borrowck)
        moved: Box<[MovedPart]>,
        target: BlockId,
        unwind: Unwind,
    },
    Return,
    /// goes on unwinding after the cleanup of a panic
    Resume,
    Unreachable,
}

impl TerminatorKind {
    fn map_types(&mut self, map: &mut impl FnMut(TypeId) -> TypeId) {
        match self {
            Self::Switch { value, r#type, .. } => {
                value.map_types(map);
                *r#type = map(*r#type);
            }
            Self::Call {
                function,
                arguments,
                ..
            } => {
                for argument in function.generics.iter_mut() {
                    *argument = map(*argument);
                }
                map_operands(arguments, map);
            }
            Self::Assert { condition, .. } => condition.map_types(map),
            Self::Drop { r#type, .. } => *r#type = map(*r#type),
            Self::Goto(_) | Self::Return | Self::Resume | Self::Unreachable => {}
        }
    }
}

#[derive(Debug, Clone)]
pub struct Terminator {
    pub kind: TerminatorKind,
    pub span: Span,
}

#[derive(Debug, Clone, Default)]
pub struct BasicBlock {
    pub statements: Vec<Statement>,
    /// `None` until the block is finished
    pub terminator: Option<Terminator>,
}

/// The first local is the return value and the parameters follow it; the first block is the entry.
#[derive(Debug, Clone)]
pub struct Body {
    locals: IdArena<LocalId, Local>,
    blocks: IdArena<BlockId, BasicBlock>,
    return_local: LocalId,
    parameters: Vec<LocalId>,
    /// the temporaries that hold the `&mut this` of a method while its arguments are evaluated
    two_phase: Vec<LocalId>,
    /// where the result type is written
    result_written: Option<Span>,
    /// where each argument of a call is written, by the block the call ends
    argument_spans: HashMap<BlockId, Vec<Span>>,
}

impl Body {
    pub fn set_result_written(&mut self, span: Option<Span>) {
        self.result_written = span;
    }

    pub fn result_written(&self) -> Option<Span> {
        self.result_written
    }

    pub fn set_argument_spans(&mut self, block: BlockId, spans: Vec<Span>) {
        self.argument_spans.insert(block, spans);
    }

    /// Where the argument at `position` of the call that ends `block` is written, when that is known.
    pub fn argument_span(&self, block: BlockId, position: usize) -> Option<Span> {
        self.argument_spans.get(&block)?.get(position).copied()
    }

    /// A method's `&mut this` is a `&` until the call: GRAMMAR's two-phase borrow.
    pub fn mark_two_phase(&mut self, local: LocalId) {
        self.two_phase.push(local);
    }

    pub fn is_two_phase(&self, local: LocalId) -> bool {
        self.two_phase.contains(&local)
    }

    /// Replaces every type that the body names, those of the calls too.
    pub fn map_types(&mut self, mut map: impl FnMut(TypeId) -> TypeId) {
        let locals: Vec<_> = self.locals.iter().map(|(id, _)| id).collect();
        for id in locals {
            let local = self.locals.force_get_mut(id);
            local.r#type = map(local.r#type);
        }
        let blocks: Vec<_> = self.blocks.iter().map(|(id, _)| id).collect();
        for id in blocks {
            let block = self.blocks.force_get_mut(id);
            for statement in &mut block.statements {
                match &mut statement.kind {
                    StatementKind::Assign { value, .. } => value.map_types(&mut map),
                    StatementKind::Forget(operand) => operand.map_types(&mut map),
                    StatementKind::StorageLive(_) | StatementKind::StorageDead(_) => {}
                }
            }
            if let Some(terminator) = &mut block.terminator {
                terminator.kind.map_types(&mut map);
            }
        }
    }

    /// Every value of the body.
    pub fn rvalues(&self) -> impl Iterator<Item = &Rvalue> {
        self.blocks()
            .flat_map(|(_, block)| block.statements.iter())
            .filter_map(|statement| match &statement.kind {
                StatementKind::Assign { value, .. } => Some(value),
                _ => None,
            })
    }

    /// Replaces what each call of the body runs.
    pub fn map_calls(&mut self, mut map: impl FnMut(&mut FunctionRef, Span)) {
        let blocks: Vec<_> = self.blocks.iter().map(|(id, _)| id).collect();
        for id in blocks {
            if let Some(terminator) = &mut self.blocks.force_get_mut(id).terminator
                && let TerminatorKind::Call { function, .. } = &mut terminator.kind
            {
                map(function, terminator.span);
            }
        }
    }

    /// A body whose return value is declared at `span`.
    pub fn new(return_type: TypeId, span: Span) -> Self {
        let mut locals = IdArena::new();
        let return_local = locals.alloc(Local {
            name: None,
            mutable: Mutable::Immut,
            r#type: return_type,
            span,
        });
        Self {
            locals,
            blocks: IdArena::new(),
            return_local,
            parameters: Vec::new(),
            two_phase: Vec::new(),
            result_written: None,
            argument_spans: HashMap::new(),
        }
    }

    /// The body of a method that only calls `target`: its `this`, a `receiver`, is dereferenced once, and the
    /// other `parameters` are passed on, dereferenced too where they say so.
    pub fn forwarding(
        return_type: TypeId,
        receiver: TypeId,
        parameters: &[(TypeId, bool)],
        target: FunctionRef,
        span: Span,
    ) -> Self {
        let mut body = Self::new(return_type, span);
        let parameter = |r#type| Local {
            name: None,
            mutable: Mutable::Immut,
            r#type,
            span,
        };
        let mut this = Place::local(body.alloc_parameter(parameter(receiver)));
        this.projections.push(Projection::Dereference);
        let mut arguments = vec![Operand::Copy(this)];
        for &(r#type, dereferenced) in parameters {
            let mut place = Place::local(body.alloc_parameter(parameter(r#type)));
            if dereferenced {
                place.projections.push(Projection::Dereference);
            }
            arguments.push(Operand::Copy(place));
        }

        let (entry, exit) = (body.alloc_block(), body.alloc_block());
        let kind = TerminatorKind::Call {
            function: target,
            arguments: Arr::from_vec(arguments),
            destination: Place::local(body.return_local),
            target: Some(exit),
            unwind: Unwind::Continue,
        };
        body.block_mut(entry).terminator = Some(Terminator { kind, span });
        let kind = TerminatorKind::Return;
        body.block_mut(exit).terminator = Some(Terminator { kind, span });
        body
    }

    /// The body of `fmt` for an enum that prints its value: `this`, a `receiver` of the enum, picks the text
    /// of its variant from `texts`, which `target` writes into the formatter.
    pub fn printing(
        return_type: TypeId,
        receiver: TypeId,
        formatter: TypeId,
        texts: Vec<Constant>,
        tag_type: TypeId,
        target: FunctionRef,
        span: Span,
    ) -> Self {
        let mut body = Self::new(return_type, span);
        let local = |r#type| Local {
            name: None,
            mutable: Mutable::Immut,
            r#type,
            span,
        };
        let mut this = Place::local(body.alloc_parameter(local(receiver)));
        this.projections.push(Projection::Dereference);
        let formatter = Place::local(body.alloc_parameter(local(formatter)));
        let tag = Place::local(body.alloc_local(local(tag_type)));

        let mut block = body.alloc_block();
        let exit = body.alloc_block();
        body.block_mut(block).statements.push(Statement {
            kind: StatementKind::Assign {
                place: tag.clone(),
                value: Rvalue::Tag(this),
            },
            span,
            written: span,
        });
        let last = texts.len().saturating_sub(1);
        for (variant, text) in texts.into_iter().enumerate() {
            let written = match variant == last {
                true => block,
                false => {
                    let (taken, next) = (body.alloc_block(), body.alloc_block());
                    let case = SwitchCase {
                        value: Literal::Uint(variant as u128),
                        target: taken,
                    };
                    let kind = TerminatorKind::Switch {
                        value: Operand::Copy(tag.clone()),
                        r#type: tag_type,
                        cases: Arr::from_vec(vec![case]),
                        otherwise: next,
                    };
                    body.block_mut(block).terminator = Some(Terminator { kind, span });
                    block = next;
                    taken
                }
            };
            let arguments = vec![Operand::Constant(text), Operand::Copy(formatter.clone())];
            let kind = TerminatorKind::Call {
                function: target.clone(),
                arguments: Arr::from_vec(arguments),
                destination: Place::local(body.return_local),
                target: Some(exit),
                unwind: Unwind::Continue,
            };
            body.block_mut(written).terminator = Some(Terminator { kind, span });
        }
        let kind = TerminatorKind::Return;
        body.block_mut(exit).terminator = Some(Terminator { kind, span });
        body
    }

    pub fn return_local(&self) -> LocalId {
        self.return_local
    }

    /// The parameters, `this` first, in order.
    pub fn parameters(&self) -> &[LocalId] {
        &self.parameters
    }

    /// Parameters are added before any other local.
    pub fn alloc_parameter(&mut self, local: Local) -> LocalId {
        let id = self.locals.alloc(local);
        self.parameters.push(id);
        id
    }

    pub fn alloc_local(&mut self, local: Local) -> LocalId {
        self.locals.alloc(local)
    }

    pub fn alloc_block(&mut self) -> BlockId {
        self.blocks.alloc(BasicBlock::default())
    }

    pub fn local(&self, id: LocalId) -> &Local {
        self.locals.force_get(id)
    }

    pub fn locals(&self) -> impl Iterator<Item = (LocalId, &Local)> {
        self.locals.iter()
    }

    pub fn block(&self, id: BlockId) -> &BasicBlock {
        self.blocks.force_get(id)
    }

    pub fn block_mut(&mut self, id: BlockId) -> &mut BasicBlock {
        self.blocks.force_get_mut(id)
    }

    pub fn blocks(&self) -> impl Iterator<Item = (BlockId, &BasicBlock)> {
        self.blocks.iter()
    }

    /// One more than the largest index of a block: the size of a list by block index.
    pub fn block_bound(&self) -> usize {
        self.blocks()
            .map(|(id, _)| id.index() + 1)
            .max()
            .unwrap_or(0)
    }

    /// The blocks that `id` can go on to, the way out of a panic included.
    pub fn successors(&self, id: BlockId) -> Vec<BlockId> {
        let cleanup = |unwind: &Unwind| match unwind {
            Unwind::Cleanup(block) => Some(*block),
            Unwind::Continue => None,
        };
        match self.block(id).terminator.as_ref().map(|it| &it.kind) {
            Some(TerminatorKind::Goto(target)) => vec![*target],
            Some(
                TerminatorKind::Assert { target, unwind, .. }
                | TerminatorKind::Drop { target, unwind, .. },
            ) => [*target].into_iter().chain(cleanup(unwind)).collect(),
            Some(TerminatorKind::Call { target, unwind, .. }) => {
                target.iter().copied().chain(cleanup(unwind)).collect()
            }
            Some(TerminatorKind::Switch {
                cases, otherwise, ..
            }) => {
                let cases = cases.iter().map(|case| case.target);
                cases.chain([*otherwise]).collect()
            }
            Some(TerminatorKind::Return | TerminatorKind::Resume | TerminatorKind::Unreachable)
            | None => Vec::new(),
        }
    }

    /// The blocks that the first one reaches, each before those it goes on to, except along a loop: the order
    /// in which a forward dataflow walks each block once where there is no loop. Its reverse is the order for a
    /// backward one.
    pub fn reverse_postorder(&self) -> Vec<BlockId> {
        let Some((entry, _)) = self.blocks().next() else {
            return Vec::new();
        };
        let mut seen = vec![false; self.block_bound()];
        let mut order = Vec::new();
        // each block with the successors it has still to go into
        let mut path = vec![(entry, self.successors(entry))];
        seen[entry.index()] = true;
        while let Some((block, next)) = path.last_mut() {
            match next.pop() {
                Some(next) if !seen[next.index()] => {
                    seen[next.index()] = true;
                    let successors = self.successors(next);
                    path.push((next, successors));
                }
                Some(_) => (),
                None => {
                    order.push(*block);
                    path.pop();
                }
            }
        }
        order.reverse();
        order
    }
}
