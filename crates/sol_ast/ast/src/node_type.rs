use vocab::{Ident, InternalType};

use crate::{Asyncness, Lifetime, Mutable};
use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    impl_sol_ids,
    span::Span,
};

impl_sol_ids!(TypeNodeId);

/// A type as written, with where it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeNode {
    pub kind: TypeNodeKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeNodeKind {
    /// A named type without arguments: `Data`.
    Custom(SharedStr),
    Internal(InternalType),
    /// A named type with arguments: `List<int>`, `Map<str, List<int>>`.
    ///
    Generic {
        name: SharedStr,
        args: Arr<GenericTypeKind>,
    },
    /// A member type of a generic type (GRAMMAR 2.11): `Map<str, int>.Entry`. The arguments are the owner's.
    Member {
        owner: Box<TypeNode>,
        name: Ident,
    },
    /// `&T` / `&mut T`, with an optional lifetime: `&'a T`, `&'a mut T`
    Ref {
        lifetime: Option<Lifetime>,
        mutable: Mutable,
        inner: Box<TypeNode>,
    },
    /// `*T`
    Pointer(Box<TypeNode>),
    /// `Fn(int) bool`, `FnMut(&T) bool`, `async Fn(A) R` (GRAMMAR 3.2): a function type or bound.
    Function {
        /// `Fn`, `FnMut` or `FnOnce`
        kind: SharedStr,
        asyncness: Asyncness,
        params: Arr<TypeNode>,
        ret: Option<Box<TypeNode>>,
    },
    /// `weak T`: a reference that does not keep its object alive (GOL.md 3), gol only
    Weak(Box<TypeNode>),
    /// `?T`, sugar for `Option<T>`
    Option(Box<TypeNode>),
    /// A type that borrows (GRAMMAR 3.1): `Lexer&` (no lifetimes: all elided), `Lexer&'a`, `Pair&['a, 'b]`.
    View {
        inner: Box<TypeNode>,
        lifetimes: Arr<Lifetime>,
    },
    /// `dyn Display + Send`: a trait object. The bounds are traits.
    Dyn(Arr<TypeNode>),
    /// `impl Iterator<Item = I>`: an opaque type.
    Impl(Arr<TypeNode>),
    /// `(int, str)`
    Tuple(Arr<TypeNode>),
    /// `(id int, name str)`
    NamedTuple(Arr<TupleField>),
    /// `[3]int`, `[_]int`, `[]int`, `[&]int`, `[&mut]int`, `[dyn]int`
    Array {
        kind: ArrayKind,
        /// `[&'a]int` and `[&'a mut]int`: only for `RefSlice` and `MutRefSlice`
        lifetime: Option<Lifetime>,
        element: Box<TypeNode>,
    },
}

impl TypeNodeKind {
    /// The node written at `span`.
    pub fn at(self, span: Span) -> TypeNode {
        TypeNode { kind: self, span }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenericTypeKind {
    Type(TypeNode),
    /// `Item = T`: binds an associated type of the trait, as in `Iterator<Item = &'a str>`
    Binding {
        name: Ident,
        ty: Box<TypeNode>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TupleField {
    pub name: Ident,
    pub ty: TypeNode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArrayKind {
    /// `[3]int`
    Fixed(u64),
    /// `[N * 2]int`: fixed, the length is a `const` expression (GRAMMAR 5.13)
    Computed(crate::ExpressionId),
    /// `[_]int`: fixed, the length is inferred from the literal
    Inferred,
    /// `[]int`: non-dynamic, the length is not written
    NoLen,
    /// `[&]int`
    RefSlice,
    /// `[&mut]int`
    MutRefSlice,
    /// `[dyn]int`
    Dynamic,
    /// `[..]int`: unsized, only behind a pointer (GRAMMAR 3.3)
    Unsized,
}
