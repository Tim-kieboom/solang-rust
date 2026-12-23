use crate::{
    ArrayKind, GenericTypeKind, TypeNode,
    visualize::{Visualize, Visualizer},
};

impl Visualize<Visualizer<'_>> for TypeNode {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        match self {
            TypeNode::Custom(name) => v.write(name),
            TypeNode::Internal(ty) => v.write(ty.as_str()),
            TypeNode::Generic { name, args } => {
                v.write(name);
                v.write("<");
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        v.write(", ");
                    }
                    match arg {
                        GenericTypeKind::Type(type_node) => v.ty(type_node),
                        GenericTypeKind::Lifetime(lifetime) => lifetime.visualize(v),
                        GenericTypeKind::Binding { name, ty } => {
                            v.write(&name.str);
                            v.write(" = ");
                            v.ty(ty);
                        }
                    }
                }
                v.write(">");
            }
            TypeNode::Ref {
                lifetime,
                mutable,
                inner,
            } => {
                v.write("&");
                v.lifetime_prefix(lifetime);
                if mutable.is_mut() {
                    v.write("mut ");
                }
                v.ty(inner);
            }
            TypeNode::Pointer(inner) => {
                v.write("*");
                v.ty(inner);
            }
            TypeNode::Function {
                kind,
                asyncness,
                params,
                ret,
            } => {
                if asyncness.is_async() {
                    v.write("async ");
                }
                v.write(kind);
                v.write("(");
                for (index, param) in params.iter().enumerate() {
                    if index != 0 {
                        v.write(", ");
                    }
                    v.ty(param);
                }
                v.write(")");
                if let Some(ret) = ret {
                    v.write(" ");
                    v.ty(ret);
                }
            }
            TypeNode::Weak(inner) => {
                v.write("weak ");
                v.ty(inner);
            }
            TypeNode::Option(inner) => {
                v.write("?");
                v.ty(inner);
            }
            TypeNode::View { inner, lifetimes } => {
                v.ty(inner);
                v.write("&");
                match lifetimes.len() {
                    0 => (),
                    1 => lifetimes[0].visualize(v),
                    _ => {
                        v.write("[");
                        for (i, lifetime) in lifetimes.iter().enumerate() {
                            if i > 0 {
                                v.write(", ");
                            }
                            lifetime.visualize(v);
                        }
                        v.write("]");
                    }
                }
            }
            TypeNode::Dyn(bounds) | TypeNode::Impl(bounds) => {
                v.write(if matches!(self, TypeNode::Dyn(_)) {
                    "dyn "
                } else {
                    "impl "
                });
                for (i, bound) in bounds.iter().enumerate() {
                    if i > 0 {
                        v.write(" + ");
                    }
                    v.ty(bound);
                }
            }
            TypeNode::Tuple(items) => {
                v.write("(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        v.write(", ");
                    }
                    v.ty(item);
                }
                v.write(")");
            }
            TypeNode::NamedTuple(fields) => {
                v.write("(");
                for (i, field) in fields.iter().enumerate() {
                    if i > 0 {
                        v.write(", ");
                    }
                    v.write(field.name.as_str());
                    v.write(" ");
                    v.ty(&field.ty);
                }
                v.write(")");
            }
            TypeNode::Array {
                kind,
                lifetime,
                element,
            } => {
                match kind {
                    ArrayKind::Fixed(len) => v.write(&format!("[{len}]")),
                    ArrayKind::Inferred => v.write("[_]"),
                    ArrayKind::NoLen => v.write("[]"),
                    ArrayKind::RefSlice | ArrayKind::MutRefSlice => {
                        v.write("[&");
                        if let Some(lifetime) = lifetime {
                            lifetime.visualize(v);
                        }
                        if matches!(kind, ArrayKind::MutRefSlice) {
                            v.write(if lifetime.is_some() { " mut" } else { "mut" });
                        }
                        v.write("]");
                    }
                    ArrayKind::Dynamic => v.write("[dyn]"),
                    ArrayKind::Unsized => v.write("[..]"),
                }
                v.ty(element);
            }
        }
    }
}
