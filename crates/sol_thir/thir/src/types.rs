//! Types as typeck knows them: transparent aliases are expanded and every name is a definition.

use ast::{ArrayKind, Mutable};
use collect::DefId;
use utils::collections::array::Arr;
use vocab::InternalType;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    /// a built-in type (`int`, `bool`, `none`, ..)
    Primitive(InternalType),
    /// a nominal type: a struct or a `distinct` type (`str`)
    Named(DefId),
    Reference {
        mutable: Mutable,
        inner: Box<Type>,
    },
    Pointer(Box<Type>),
    Tuple(Arr<Type>),
    Array {
        kind: ArrayKind,
        element: Box<Type>,
    },
    /// the type is wrong or not supported; its fault is already reported
    Error,
}
