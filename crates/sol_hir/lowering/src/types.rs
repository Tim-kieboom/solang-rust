use ast::{GenericTypeKind, TypeNode};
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
    pub(crate) fn lower_type(&mut self, node: &TypeNode, span: Span) -> Type {
        let kind = match node {
            TypeNode::Custom(name) if &**name == "_" => TypeKind::Infer,
            TypeNode::Custom(name) => TypeKind::Path(self.type_path(name, Arr::new(), span)),
            TypeNode::Internal(primitive) => {
                TypeKind::Path(Path::new(Resolution::Primitive(*primitive), span))
            }
            TypeNode::Generic { name, args } => return self.generic_type(name, args, span),
            TypeNode::Ref {
                lifetime,
                mutable,
                inner,
            } => TypeKind::Ref {
                lifetime: lifetime.clone(),
                mutable: *mutable,
                inner: Box::new(self.lower_type(inner, span)),
            },
            TypeNode::Pointer(inner) => TypeKind::Pointer(Box::new(self.lower_type(inner, span))),
            TypeNode::Function {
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
                parameters: self.types(params, span),
                return_type: ret.as_ref().map(|ret| Box::new(self.lower_type(ret, span))),
            },
            TypeNode::Weak(inner) => TypeKind::Weak(Box::new(self.lower_type(inner, span))),
            TypeNode::Option(inner) => TypeKind::Optional(Box::new(self.lower_type(inner, span))),
            TypeNode::View { inner, lifetimes } => TypeKind::View {
                inner: Box::new(self.lower_type(inner, span)),
                lifetimes: lifetimes.clone(),
            },
            TypeNode::Dyn(bounds) => TypeKind::Dyn(self.types(bounds, span)),
            TypeNode::Impl(bounds) => TypeKind::Opaque(self.types(bounds, span)),
            TypeNode::Tuple(items) => TypeKind::Tuple(self.types(items, span)),
            TypeNode::NamedTuple(fields) => TypeKind::NamedTuple(Arr::from_vec(
                fields
                    .iter()
                    .map(|field| NamedTypeField {
                        name: field.name.clone(),
                        r#type: self.lower_type(&field.ty, span),
                    })
                    .collect(),
            )),
            TypeNode::Array {
                kind,
                lifetime,
                element,
            } => TypeKind::Array {
                kind: *kind,
                lifetime: lifetime.clone(),
                element: Box::new(self.lower_type(element, span)),
            },
        };
        Type::new(kind, span)
    }

    pub(crate) fn types(&mut self, nodes: &[TypeNode], span: Span) -> Arr<Type> {
        Arr::from_vec(
            nodes
                .iter()
                .map(|node| self.lower_type(node, span))
                .collect(),
        )
    }

    /// `List<int>`, `Iterator<Item = T>`: the name, its type arguments and the bindings of associated types.
    fn generic_type(&mut self, name: &str, args: &[GenericTypeKind], span: Span) -> Type {
        let mut generics = Vec::new();
        let mut bindings = Vec::new();
        for arg in args {
            match arg {
                GenericTypeKind::Type(node) => generics.push(self.lower_type(node, span)),
                // lifetimes are not arguments of a type in the HIR: a view type names them
                GenericTypeKind::Lifetime(_) => (),
                GenericTypeKind::Binding { name, ty } => bindings.push(AssociatedTypeBinding {
                    name: name.clone(),
                    r#type: self.lower_type(ty, span),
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

    /// What a type name means: this type, a generic parameter, or an item of the scope. What follows `This`
    /// or a parameter (`This.Item`, `T.Output`) is for typeck, so it stays as the tail of the path.
    pub(crate) fn type_path(&mut self, name: &str, generics: Arr<Type>, span: Span) -> Path {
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

        let resolution = match self.local_type(name) {
            Some(resolution) => resolution,
            None => self.scope_resolution(name, Slot::Type, span),
        };
        let mut path = Path::new(resolution, span);
        path.generics = generics;
        path
    }

    /// `This` or a generic parameter in scope.
    fn local_type(&self, name: &str) -> Option<Resolution> {
        if name == "This" {
            return Some(Resolution::ThisType);
        }
        let generic = self
            .generics
            .iter()
            .rev()
            .find(|generic| generic.name == name)?;
        Some(Resolution::Generic {
            owner: generic.owner,
            index: generic.index,
        })
    }

    /// Looks `name` up in the scope of the file and reports what the lookup says when it fails.
    pub(crate) fn scope_resolution(&mut self, name: &str, slot: Slot, span: Span) -> Resolution {
        match self.lookup(name, slot, span) {
            Some(resolution) => resolution,
            None => {
                self.cx
                    .fault(LowerFaultKind::UnknownName { name: name.into() }, span);
                Resolution::Error
            }
        }
    }

    /// `None` when nothing binds the name, or when the lookup faulted (the fault is reported here).
    pub(crate) fn lookup(&mut self, name: &str, slot: Slot, span: Span) -> Option<Resolution> {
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
