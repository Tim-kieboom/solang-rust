//! Types as typeck knows them: transparent aliases are expanded and every name is a definition.

use ast::{ArrayKind, Mutable};
use collect::DefId;
use utils::collections::{array::Arr, shared_str::SharedStr};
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
        name: SharedStr,
    },
    Reference {
        mutable: Mutable,
        inner: TypeId,
    },
    Pointer(TypeId),
    Tuple(Arr<TypeId>),
    Array {
        kind: ArrayKind,
        element: TypeId,
    },
    /// the value of a `const N uint` parameter, where a type argument is one
    Length(u64),
    /// `[N]T` for a parameter `N`: `length` is that parameter until an instance gives it a `Length`, and the
    /// type table makes an `Array` of it then
    Counted {
        length: TypeId,
        element: TypeId,
    },
    /// `T.Item`, the associated type of a trait for a type that is not known yet. A program has none: the impl
    /// gives the type.
    Associated {
        base: TypeId,
        /// as the trait declares it
        associated: DefId,
    },
    /// `impl Bound` as the return type of `function`, with the function's type parameters: one type that only the
    /// function knows. `associated` holds what the bounds say of the associated types.
    Opaque {
        function: DefId,
        arguments: Arr<TypeId>,
        associated: Arr<(DefId, TypeId)>,
    },
    /// `dyn Trait`, a value of some type that implements the trait; only behind a pointer
    Dyn {
        r#trait: DefId,
        /// what each associated type of the trait and its supertraits is, in definition order
        associated: Arr<(DefId, TypeId)>,
    },
    /// `u8 limit 0..=100`: the values of `base`, an integer or `char`, from `low` to `high`. Two with the same
    /// base and range are the same type.
    Limited {
        base: InternalType,
        low: i128,
        high: i128,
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
