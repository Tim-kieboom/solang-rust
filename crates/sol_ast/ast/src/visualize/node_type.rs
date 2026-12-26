use crate::{
    ArrayKind, GenericTypeKind, TypeNode, TypeNodeKind,
    visualize::{Visualize, Visualizer},
};

impl Visualize<Visualizer<'_>> for TypeNode {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        match &self.kind {
            TypeNodeKind::Custom(name) => v.write(name),
            TypeNodeKind::Internal(ty) => v.write(ty.as_str()),
            TypeNodeKind::Generic { name, args } => {
                v.write(name);
                v.write("<");
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        v.write(", ");
                    }
                    match arg {
                        GenericTypeKind::Type(type_node) => v.ty(type_node),
                        GenericTypeKind::Binding { name, ty } => {
                            v.write(&name.str);
                            v.write(" = ");
                            v.ty(ty);
                        }
                    }
                }
                v.write(">");
            }
            TypeNodeKind::Member { owner, name } => {
                v.ty(owner);
                v.write(".");
                v.write(&name.str);
            }
            TypeNodeKind::Ref {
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
            TypeNodeKind::Pointer(inner) => {
                v.write("*");
                v.ty(inner);
            }
            TypeNodeKind::Function {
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
            TypeNodeKind::Weak(inner) => {
                v.write("weak ");
                v.ty(inner);
            }
            TypeNodeKind::Option(inner) => {
                v.write("?");
                v.ty(inner);
            }
            TypeNodeKind::View { inner, lifetimes } => {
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
            TypeNodeKind::Dyn(bounds) | TypeNodeKind::Impl(bounds) => {
                v.write(if matches!(self.kind, TypeNodeKind::Dyn(_)) {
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
            TypeNodeKind::Tuple(items) => {
                v.write("(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        v.write(", ");
                    }
                    v.ty(item);
                }
                v.write(")");
            }
            TypeNodeKind::NamedTuple(fields) => {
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
            TypeNodeKind::Array {
                kind,
                lifetime,
                element,
            } => {
                match kind {
                    ArrayKind::Fixed(len) => v.write(&format!("[{len}]")),
                    ArrayKind::Computed(length) => {
                        v.write("[");
                        v.expression(*length);
                        v.write("]");
                    }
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
