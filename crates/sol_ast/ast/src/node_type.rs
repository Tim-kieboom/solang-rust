use tokenizer::token::{Ident, internal_type::InternalType};

use crate::{Asyncness, Lifetime, Mutable};
use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    impl_sol_ids,
};

impl_sol_ids!(TypeNodeId);

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TypeNode {
    /// A named type without arguments: `Data`.
    Custom(SharedStr),
    Internal(InternalType),
    /// A named type with arguments: `List<int>`, `Map<str, List<int>>`.
    ///
    /// Lifetime arguments come first: `Entry<'a, int>`.
    Generic {
        name: SharedStr,
        args: Arr<GenericTypeKind>,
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

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GenericTypeKind {
    Type(TypeNode),
    Lifetime(Lifetime),
    /// `Item = T`: binds an associated type of the trait, as in `Iterator<Item = &'a str>`
    Binding {
        name: Ident,
        ty: Box<TypeNode>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TupleField {
    pub name: Ident,
    pub ty: TypeNode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ArrayKind {
    /// `[3]int`
    Fixed(u64),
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
