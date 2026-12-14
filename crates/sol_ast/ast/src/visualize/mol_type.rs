use crate::{
    ArrayKind, TypeNode,
    visualize::{Visualize, Visualizer},
};

impl Visualize for TypeNode {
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
                    v.ty(arg);
                }
                v.write(">");
            }
            TypeNode::Ref { mutable, inner } => {
                v.write(if *mutable { "&mut " } else { "&" });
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
            TypeNode::Array { kind, element } => {
                match kind {
                    ArrayKind::Fixed(len) => v.write(&format!("[{len}]")),
                    ArrayKind::Inferred => v.write("[_]"),
                    ArrayKind::NoLen => v.write("[]"),
                    ArrayKind::RefSlice => v.write("[&]"),
                    ArrayKind::MutRefSlice => v.write("[&mut]"),
                    ArrayKind::Dynamic => v.write("[dyn]"),
                }
                v.ty(element);
            }
        }
    }
}
