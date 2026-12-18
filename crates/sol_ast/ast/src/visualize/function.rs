use crate::{
    Function, FunctionKind, Generic, InnerFunctionSignature, Parameter, ThisType,
    visualize::{Visualize, Visualizer, declaration::generics},
};

impl Visualize for Function {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.signature(&self.signature, true);
        v.write(" ");
        v.body(self.body);
    }
}

impl<'a> Visualizer<'a> {
    /// `name(a int) ret`, with `Type.` in front for a method when `with_receiver`.
    pub(super) fn signature(&mut self, signature: &InnerFunctionSignature, with_receiver: bool) {
        self.attributes(&signature.attributes);
        match signature.modifier {
            crate::TypeModifier::Mut => (),
            crate::TypeModifier::Immut => self.write("immut "),
            crate::TypeModifier::Comptime => self.write("const "),
        }

        // `int.name(this, a int)` for methods, `name(a int)` otherwise
        let mut this = ThisType::NONE;
        let mut this_lifetime = None;
        match &signature.kind {
            FunctionKind::Normal => (),
            // `Data.(name str)`: the return type is the type itself
            FunctionKind::Cast { ty } => {
                self.ty(ty);
                self.write(".(");
                for (index, parameter) in signature.parameters.iter().enumerate() {
                    if index != 0 {
                        self.write(", ");
                    }
                    parameter.visualize(self);
                }
                self.write(")");
                return;
            }
            FunctionKind::Method {
                ty,
                this: flags,
                this_lifetime: lifetime,
            } => {
                if with_receiver {
                    self.ty(ty);
                    self.write("::");
                }
                this = flags.clone();
                this_lifetime = lifetime.clone();
            }
        }

        self.write(signature.name.as_str());
        generics(self, &signature.lifetimes, &signature.generics);
        self.write("(");

        let mut first = true;
        if this.contains(ThisType::HAS_THIS) {
            if this.contains(ThisType::HAS_REF) {
                self.write("&");
                if let Some(lifetime) = &this_lifetime {
                    lifetime.visualize(self);
                    self.write(" ");
                }
            }
            if this.contains(ThisType::HAS_MUT) {
                self.write("mut ");
            }
            self.write("this");
            first = false;
        }

        for parameter in signature.parameters.iter() {
            if !first {
                self.write(", ");
            }
            first = false;
            parameter.visualize(self);
        }
        self.write(") ");
        self.ty(&signature.return_type);
    }
}

impl Visualize for Generic {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.write(self.name.as_str());
        v.bounds(&self.bounds, &self.lifetime_bounds);
    }
}

impl Visualize for Parameter {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.attributes(&self.attributes);
        if self.mutable.is_mut() {
            v.write("mut ");
        }
        v.write(self.name.as_str());
        v.write(" ");
        v.ty(&self.ty);
        if let Some(default) = self.default {
            v.write(" = ");
            v.expression(default);
        }
    }
}
