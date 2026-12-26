//! Types as the HIR holds them: paths resolved, sugar kept where typeck wants it (`?T`, `[dyn]T`).

use ast::{ArrayKind, Asyncness, Lifetime, Mutable};
use utils::{collections::array::Arr, span::Span};
use vocab::Ident;

use crate::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Type {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    /// a built-in, a declared type, a generic parameter or `This`: the path says which, its generics are the
    /// arguments (`List<int>`)
    Path(Path),
    /// `Iterator<Item = T>` binds an associated type: the bindings of a path in a bound or an `impl`/`dyn` type
    Bound {
        path: Path,
        bindings: Arr<AssociatedTypeBinding>,
    },
    Ref {
        lifetime: Option<Lifetime>,
        mutable: Mutable,
        inner: Box<Type>,
    },
    Pointer(Box<Type>),
    /// `Fn(A) R`, `FnMut`, `FnOnce`, `async Fn(A) R`
    Function {
        kind: FunctionTraitKind,
        asyncness: Asyncness,
        parameters: Arr<Type>,
        return_type: Option<Box<Type>>,
    },
    /// `weak T` (gol only)
    Weak(Box<Type>),
    /// `?T`
    Optional(Box<Type>),
    /// `Lexer&`, `Lexer&'a`, `Pair&['a, 'b]`: no lifetimes means every one is elided
    View {
        inner: Box<Type>,
        lifetimes: Arr<Lifetime>,
    },
    Dyn(Arr<Type>),
    Opaque(Arr<Type>),
    Tuple(Arr<Type>),
    NamedTuple(Arr<NamedTypeField>),
    Array {
        kind: ArrayKind,
        /// the body of the length of an [`ArrayKind::Computed`] one
        length: Option<crate::BodyId>,
        lifetime: Option<Lifetime>,
        element: Box<Type>,
    },
    /// `_`, or a type left out where inference fills it in
    Infer,
    /// the type did not resolve; resolve already reported it
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssociatedTypeBinding {
    pub name: Ident,
    pub r#type: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NamedTypeField {
    pub name: Ident,
    pub r#type: Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FunctionTraitKind {
    Fn,
    FnMut,
    FnOnce,
}

impl Type {
    pub fn new(kind: TypeKind, span: Span) -> Self {
        Self { kind, span }
    }

    pub fn error(span: Span) -> Self {
        Self::new(TypeKind::Error, span)
    }

    pub fn infer(span: Span) -> Self {
        Self::new(TypeKind::Infer, span)
    }
}
