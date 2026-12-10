use crate::{
    Function, FunctionKind, Parameter, ThisType,
    visualize::{Visualize, Visualizer},
};

impl Visualize for Function {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        let signature = &self.signature;

        // `int.name(this, a int)` for methods, `name(a int)` otherwise
        let mut this = ThisType::NONE;
        match &signature.kind {
            FunctionKind::Normal => (),
            FunctionKind::Method { ty, this: flags } => {
                v.ty(ty);
                v.write(".");
                this = flags.clone();
            }
        }

        v.write(signature.name.as_str());
        v.write("(");

        let mut first = true;
        if this.contains(ThisType::HAS_THIS) {
            if this.contains(ThisType::HAS_REF) {
                v.write("&");
            }
            if this.contains(ThisType::HAS_MUT) {
                v.write("mut ");
            }
            v.write("this");
            first = false;
        }

        for parameter in signature.parameter.iter() {
            if !first {
                v.write(", ");
            }
            first = false;
            parameter.visualize(v);
        }
        v.write(")");

        if let Some(ty) = &signature.return_type {
            v.write(" ");
            v.ty(ty);
        }

        v.write(" ");
        v.body(self.body);
    }
}

impl Visualize for Parameter {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        if self.is_mut {
            v.write("mut ");
        }
        v.write(self.name.as_str());
        v.write(" ");
        v.ty(&self.ty);
    }
}
