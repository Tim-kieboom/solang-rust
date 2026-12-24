//! Types as typeck knows them: transparent aliases are expanded and every name is a definition.

use ast::{ArrayKind, Mutable};
use collect::DefId;
use utils::collections::array::Arr;
use vocab::InternalType;

use crate::TypeId;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    /// a built-in type (`int`, `bool`, `none`, ..)
    Primitive(InternalType),
    /// a nominal type: a struct or a `distinct` type (`str`), with the type arguments it was given
    Named {
        def: DefId,
        arguments: Arr<TypeId>,
    },
    /// a type parameter of the item around it, numbered in the order they are declared
    Parameter {
        index: u32,
        name: Box<str>,
    },
    Reference {
        mutable: Mutable,
        inner: TypeId,
    },
    Pointer(TypeId),
    /// `Ptr<T>`, an unowned and unchecked pointer; only `Ptr<u8>` until generics
    RawPointer(TypeId),
    Tuple(Arr<TypeId>),
    Array {
        kind: ArrayKind,
        element: TypeId,
    },
    /// `T.Item`, the associated type of a trait for a type that is not known yet. A program has none: the impl
    /// gives the type.
    Associated {
        base: TypeId,
        /// as the trait declares it
        associated: DefId,
    },
    /// `dyn Trait`, a value of some type that implements the trait; only behind a pointer
    Dyn {
        r#trait: DefId,
        /// what each associated type of the trait and its supertraits is, in definition order
        associated: Arr<(DefId, TypeId)>,
    },
    /// the type is wrong or not supported; its fault is already reported
    Error,
}

impl Type {
    /// The nominal type `def`, which takes no arguments.
    pub fn named(def: DefId) -> Self {
        Self::Named {
            def,
            arguments: Arr::new(),
        }
    }
}
