use tokenizer::token::{Ident, internal_type::InternalType};

use crate::Lifetime;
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
        mutable: bool,
        inner: Box<TypeNode>,
    },
    /// `*T`
    Pointer(Box<TypeNode>),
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
}
