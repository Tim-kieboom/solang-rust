use crate::{
    ArrayKind, TypeNode,
    visualize::{Visualize, Visualizer},
};

impl Visualize for TypeNode {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        match self {
            TypeNode::Custom(name) => v.write(name),
            TypeNode::Internal(ty) => v.write(ty.as_str()),
            TypeNode::Generic {
                name,
                lifetimes,
                args,
            } => {
                v.write(name);
                v.write("<");
                for (i, lifetime) in lifetimes.iter().enumerate() {
                    if i > 0 {
                        v.write(", ");
                    }
                    lifetime.visualize(v);
                }
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 || !lifetimes.is_empty() {
                        v.write(", ");
                    }
                    v.ty(arg);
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
                if *mutable {
                    v.write("mut ");
                }
                v.ty(inner);
            }
            TypeNode::Pointer(inner) => {
                v.write("*");
                v.ty(inner);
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
                }
                v.ty(element);
            }
        }
    }
}
