use crate::{
    TypeNode,
    visualize::{Visualize, Visualizer},
};

impl Visualize for TypeNode {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        match self {
            TypeNode::Custom(name) => v.write(name),
            TypeNode::Internal(ty) => v.write(ty.as_str()),
        }
    }
}
