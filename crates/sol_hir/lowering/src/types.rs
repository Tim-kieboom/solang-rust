use ast::{ArrayKind, GenericTypeKind, TypeNode, TypeNodeKind};
use collect::{DefId, DefKind, Namespace};
use hir::{
    AssociatedTypeBinding, BodyKind, FunctionTraitKind, NamedTypeField, Path, Resolution,
    TailSegment, Type, TypeKind,
};
use resolve::{PathRoot, RawPath, Res, Slot};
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
                length: match kind {
                    ArrayKind::Computed(length) => {
                        Some(self.standalone_body(BodyKind::Compile, *length, &[], span))
                    }
                    _ => None,
                },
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
            && let Some(path) = self.member_type_path(head, rest, &generics, span)
        {
            return path;
        }
        // `field.ty`: a type that a compile-time value holds
        if let Some((head, "ty")) = name.split_once('.') {
            let head = vocab::Ident {
                span,
                str: SharedStr::new(head),
            };
            if let Some(resolution @ Resolution::Local(_)) = self.variable_or_this(&head) {
                let mut path = Path::new(resolution, span);
                path.tail = Arr::from_vec(vec![TailSegment {
                    name: vocab::Ident {
                        span,
                        str: SharedStr::new("ty"),
                    },
                    generics,
                }]);
                return path;
            }
        }
        // `This` on the right of a member `type` is the owner
        if &**name == "This"
            && let Some(owner) = self.aliased_owner()
        {
            let mut path = Path::new(Resolution::Definition(owner), span);
            path.generics = generics;
            return path;
        }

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

        if let Some(path) = self.qualified_type(name, &generics, span) {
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

    /// A type named through its package (GRAMMAR 5.43): `util.Point`, `crate.util.Point`, `extern.a.Point`.
    /// `None` when `name` does not start at a root or at a package that is in scope.
    fn qualified_type(
        &mut self,
        name: &SharedStr,
        generics: &Arr<Type>,
        span: Span,
    ) -> Option<Path> {
        let raw = RawPath::dotted(name, span);
        if raw.root == PathRoot::Name {
            let (head, _) = name.split_once('.')?;
            let head = SharedStr::new(head);
            let package = self
                .cx
                .resolver
                .lookup_name(&self.viewer, Slot::Package, &head, span);
            if !matches!(package, Ok(Some(_))) {
                return None;
            }
        }

        let resolved = self
            .cx
            .resolver
            .resolve_path(&self.viewer, &raw, Namespace::Type);
        let path = match resolved {
            // what is left over names nothing: a type has no types in it but its members
            Ok(resolved) if !resolved.tail.is_empty() => {
                let kind = LowerFaultKind::UnknownName {
                    name: (&**name).into(),
                };
                self.cx.fault(kind, span);
                Path::error(span)
            }
            Ok(resolved) => {
                let mut path = self.resolved_path(resolved, span);
                path.generics = generics.clone();
                path
            }
            Err(fault) => {
                self.unresolved(fault);
                Path::error(span)
            }
        };
        Some(path)
    }

    /// `This.Entry` or `MyMap.Entry` (GRAMMAR 2.11); `None` when `rest` names no member type of `head`.
    fn member_type_path(
        &mut self,
        head: &str,
        rest: &str,
        generics: &Arr<Type>,
        span: Span,
    ) -> Option<Path> {
        if head == "This" && self.barrier == 0 {
            let member = self.this_member(rest)?;
            // the owner's parameters are in front of any other in scope
            let count = self.cx.map.member_generics(member).unwrap_or(0);
            let arguments: Vec<_> = self
                .generics
                .iter()
                .take(count)
                .map(|generic| {
                    let resolution = Resolution::Generic {
                        owner: generic.owner,
                        index: generic.index,
                    };
                    Type::new(TypeKind::Path(Path::new(resolution, span)), span)
                })
                .collect();
            let mut path = Path::new(Resolution::Definition(member), span);
            path.generics = Arr::from_vec(arguments);
            return Some(path);
        }
        if self.local_type(head).is_some() {
            return None;
        }

        let owner = match self.body_type(head) {
            Some(def) => def,
            None => match self.lookup(&SharedStr::new(head), Slot::Type, span)? {
                Resolution::Definition(def) => def,
                _ => return None,
            },
        };
        let segments = RawPath::dotted(rest, span).segments;
        match self
            .cx
            .resolver
            .resolve_members(&self.viewer, owner, &segments)
        {
            Ok(resolved) => {
                let Res::Definition(def) = resolved.res else {
                    return None;
                };
                let is_member_type = self.cx.resolver.member_generics(def).is_some();
                if !resolved.tail.is_empty() || !is_member_type {
                    return None;
                }
                let mut path = Path::new(Resolution::Definition(def), span);
                path.generics = generics.clone();
                Some(path)
            }
            Err(fault) => {
                self.cx
                    .fault(LowerFaultKind::Resolve(fault.kind), fault.span);
                Some(Path::error(span))
            }
        }
    }

    /// The struct or enum that `This` is here: the one declared, or the one whose member or method this is.
    fn this_owner(&self) -> Option<DefId> {
        let mut definition = self.cx.map.definition(self.owner)?;
        while !matches!(definition.kind(), DefKind::Struct | DefKind::Enum) {
            definition = self.cx.map.definition(definition.parent()?)?;
        }
        Some(definition.id())
    }

    /// The member type of `This` called `name`.
    pub(crate) fn this_member(&self, name: &str) -> Option<DefId> {
        let map = self.cx.map;
        map.members_of(self.this_owner()?)
            .iter()
            .copied()
            .find(|id| {
                map.member_generics(*id).is_some()
                    && map
                        .definition(*id)
                        .is_some_and(|member| &**member.name() == name)
            })
    }

    /// The owner of the member `type` that is lowered.
    fn aliased_owner(&self) -> Option<DefId> {
        let definition = self.cx.map.definition(self.owner)?;
        let is_member_alias = definition.kind() == DefKind::TypeAlias;
        definition.parent().filter(|_| is_member_alias)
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
                self.unknown_name(name, span);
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
