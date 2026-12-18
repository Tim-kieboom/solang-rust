use crate::{
    Attribute, Lifetime,
    visualize::{Visualize, Visualizer},
};

impl Visualize for Lifetime {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.write("'");
        v.write(self.name.as_str());
    }
}

impl Visualize for Attribute {
    /// `#[name]`, `#[name(args)]` or `#![name(args)]`; the arguments are printed token by token.
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.write(if self.kind.is_node() { "#[" } else { "#![" });
        v.write(&self.name);
        if let Some(arguments) = &self.arguments {
            v.write("(");
            for (index, token) in arguments.iter().enumerate() {
                if index != 0 {
                    v.write(" ");
                }
                v.write(&token.kind.to_string());
            }
            v.write(")");
        }
        v.write("]");
    }
}

impl Visualizer<'_> {
    /// Every attribute on a line of its own, in front of the node that follows.
    pub(super) fn attributes(&mut self, attributes: &[Attribute]) {
        for attribute in attributes {
            attribute.visualize(self);
            self.newline();
        }
    }

    /// `'a ` when there is a lifetime, nothing otherwise.
    pub(super) fn lifetime_prefix(&mut self, lifetime: &Option<Lifetime>) {
        if let Some(lifetime) = lifetime {
            lifetime.visualize(self);
            self.write(" ");
        }
    }
}
