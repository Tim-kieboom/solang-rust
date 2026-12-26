use ast::{GenericTypeKind, TypeNode, TypeNodeKind};
use hir::{
    AssociatedTypeBinding, FunctionTraitKind, NamedTypeField, Path, Resolution, TailSegment, Type,
    TypeKind,
};
use resolve::{Res, Slot};
use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    span::Span,
};

use crate::{LowerFaultKind, function::Lowerer};

impl Lowerer<'_, '_> {
    pub(crate) fn lower_type(&mut self, node: &TypeNode) -> Type {
        let span = node.span;
        let kind = match &node.kind {
            TypeNodeKind::Custom(name) if &**name == "_" => TypeKind::Infer,
            TypeNodeKind::Custom(name) => TypeKind::Path(self.type_path(name, Arr::new(), span)),
            TypeNodeKind::Internal(primitive) => {
                TypeKind::Path(Path::new(Resolution::Primitive(*primitive), span))
            }
            TypeNodeKind::Generic { name, args } => return self.generic_type(name, args, span),
            // the arguments are the owner's, and the member has no others
            TypeNodeKind::Member { owner, name } => {
                return self.member_of_generic(owner, name, span);
            }
            TypeNodeKind::Ref {
                lifetime,
                mutable,
                inner,
            } => TypeKind::Ref {
                lifetime: lifetime.clone(),
                mutable: *mutable,
                inner: Box::new(self.lower_type(inner)),
            },
            TypeNodeKind::Pointer(inner) => TypeKind::Pointer(Box::new(self.lower_type(inner))),
            TypeNodeKind::Function {
                kind,
                asyncness,
                params,
                ret,
            } => TypeKind::Function {
                kind: match &**kind {
                    "FnMut" => FunctionTraitKind::FnMut,
                    "FnOnce" => FunctionTraitKind::FnOnce,
                    _ => FunctionTraitKind::Fn,
                },
                asyncness: *asyncness,
                parameters: self.types(params),
                return_type: ret.as_ref().map(|ret| Box::new(self.lower_type(ret))),
            },
            TypeNodeKind::Weak(inner) => TypeKind::Weak(Box::new(self.lower_type(inner))),
            TypeNodeKind::Option(inner) => TypeKind::Optional(Box::new(self.lower_type(inner))),
            TypeNodeKind::View { inner, lifetimes } => TypeKind::View {
                inner: Box::new(self.lower_type(inner)),
                lifetimes: lifetimes.clone(),
            },
            TypeNodeKind::Dyn(bounds) => TypeKind::Dyn(self.types(bounds)),
            TypeNodeKind::Impl(bounds) => TypeKind::Opaque(self.types(bounds)),
            TypeNodeKind::Tuple(items) => TypeKind::Tuple(self.types(items)),
            TypeNodeKind::NamedTuple(fields) => TypeKind::NamedTuple(Arr::from_vec(
                fields
                    .iter()
                    .map(|field| NamedTypeField {
                        name: field.name.clone(),
                        r#type: self.lower_type(&field.ty),
                    })
                    .collect(),
            )),
            TypeNodeKind::Array {
                kind,
                lifetime,
                element,
            } => TypeKind::Array {
                kind: *kind,
                lifetime: lifetime.clone(),
                element: Box::new(self.lower_type(element)),
            },
        };
        Type::new(kind, span)
    }

    pub(crate) fn types(&mut self, nodes: &[TypeNode]) -> Arr<Type> {
        Arr::from_vec(nodes.iter().map(|node| self.lower_type(node)).collect())
    }

    /// `List<int>`, `Iterator<Item = T>`: the name, its type arguments and the bindings of associated types.
    fn generic_type(&mut self, name: &SharedStr, args: &[GenericTypeKind], span: Span) -> Type {
        let mut generics = Vec::new();
        let mut bindings = Vec::new();
        for arg in args {
            match arg {
                GenericTypeKind::Type(node) => generics.push(self.lower_type(node)),
                GenericTypeKind::Binding { name, ty } => bindings.push(AssociatedTypeBinding {
                    name: name.clone(),
                    r#type: self.lower_type(ty),
                }),
            }
        }

        let path = self.type_path(name, Arr::from_vec(generics), span);
        let kind = if bindings.is_empty() {
            TypeKind::Path(path)
        } else {
            TypeKind::Bound {
                path,
                bindings: Arr::from_vec(bindings),
            }
        };
        Type::new(kind, span)
    }

    /// `Map<str, int>.Entry`.
    fn member_of_generic(&mut self, owner: &TypeNode, member: &vocab::Ident, span: Span) -> Type {
        let TypeNodeKind::Generic { name, args } = &owner.kind else {
            return Type::new(TypeKind::Infer, span);
        };
        let joined = format!("{}.{}", &**name, member.as_str());
        self.generic_type(&SharedStr::new(&joined), args, span)
    }

    /// What a type name means: this type, a generic parameter, or an item of the scope. What follows `This`
    /// or a parameter (`This.Item`, `T.Output`) is for typeck, so it stays as the tail of the path.
    pub(crate) fn type_path(&mut self, name: &SharedStr, generics: Arr<Type>, span: Span) -> Path {
        if let Some((head, rest)) = name.split_once('.')
            && let Some(resolution) = self.local_type(head)
        {
            let mut tail: Vec<TailSegment> = rest
                .split('.')
                .map(|segment| TailSegment {
                    name: vocab::Ident {
                        span,
                        str: SharedStr::new(segment),
                    },
                    generics: Arr::new(),
                })
                .collect();
            if let Some(last) = tail.last_mut() {
                last.generics = generics;
            }
            let mut path = Path::new(resolution, span);
            path.tail = Arr::from_vec(tail);
            return path;
        }

        let found = self
            .local_type(name)
            .or_else(|| self.body_type(name).map(Resolution::Definition));
        let resolution = match found {
            Some(resolution) => resolution,
            None => self.scope_resolution(name, Slot::Type, span),
        };
        let mut path = Path::new(resolution, span);
        path.generics = generics;
        path
    }

    /// `This` or a generic parameter in scope.
    pub(crate) fn local_type(&self, name: &str) -> Option<Resolution> {
        // a function in a body does not see the `This` around it (GRAMMAR 4.5)
        if name == "This" && self.barrier == 0 {
            return Some(Resolution::ThisType);
        }
        let generic = self
            .generics
            .iter()
            .rev()
            .find(|generic| &*generic.name == name)?;
        Some(Resolution::Generic {
            owner: generic.owner,
            index: generic.index,
        })
    }

    /// Looks `name` up in the scope of the file and reports what the lookup says when it fails.
    pub(crate) fn scope_resolution(
        &mut self,
        name: &SharedStr,
        slot: Slot,
        span: Span,
    ) -> Resolution {
        match self.lookup(name, slot, span) {
            Some(resolution) => resolution,
            None => {
                self.cx.fault(
                    LowerFaultKind::UnknownName {
                        name: (&**name).into(),
                    },
                    span,
                );
                Resolution::Error
            }
        }
    }

    /// `None` when nothing binds the name, or when the lookup faulted (the fault is reported here).
    pub(crate) fn lookup(
        &mut self,
        name: &SharedStr,
        slot: Slot,
        span: Span,
    ) -> Option<Resolution> {
        match self.cx.resolver.lookup_name(&self.viewer, slot, name, span) {
            Ok(Some(Res::Definition(def))) => Some(Resolution::Definition(def)),
            Ok(Some(_)) => {
                self.cx.fault(
                    LowerFaultKind::Resolve(resolve::ResolveFaultKind::PathNotValue),
                    span,
                );
                Some(Resolution::Error)
            }
            Ok(None) => None,
            Err(fault) => {
                self.cx
                    .fault(LowerFaultKind::Resolve(fault.kind), fault.span);
                Some(Resolution::Error)
            }
        }
    }
}
