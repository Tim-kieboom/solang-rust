use crate::{
    BodyId, Function, FunctionKind, GenericType, InnerFunctionSignature, LifetimeParameter,
    Parameter, ParameterThis, StatementKind, ThisType,
    visualize::{
        Visualize, Visualizer,
        declaration::{generics, visibility},
    },
};

impl Visualize<Visualizer<'_>> for Function {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.signature(&self.signature, true);
        if matches!(self.signature.kind, FunctionKind::Constant) || self.signature.constant {
            v.constant_value(self.body);
            return;
        }
        v.before_body(&self.signature.contracts);
        v.body(self.body);
    }
}

impl<'a> Visualizer<'a> {
    /// ` => value` of an associated constant, whose body is that one expression.
    pub(super) fn constant_value(&mut self, body: BodyId) {
        let krate = self.krate;
        let value = krate.bodies.get(body).ok().and_then(|body| {
            let statement = krate.statements.get(*body.statements.first()?).ok()?;
            match statement.kind {
                StatementKind::Expression { value, .. } => Some(value),
                _ => None,
            }
        });
        self.write(" => ");
        match value {
            Some(value) => self.expression(value),
            None => self.unprinted("missing value"),
        }
    }

    /// What stands between a signature and its body: a space, or one clause per line and the body on its own
    /// line when there are contracts.
    pub(super) fn before_body(&mut self, contracts: &[crate::Contract]) {
        if contracts.is_empty() {
            self.write(" ");
            return;
        }

        self.contract_lines(contracts);
        self.newline();
    }

    /// One indented line per clause, after a signature.
    pub(super) fn contract_lines(&mut self, contracts: &[crate::Contract]) {
        self.indented(|v| {
            for contract in contracts {
                v.newline();
                v.write(match contract.kind {
                    crate::ContractKind::Requires => "requires ",
                    crate::ContractKind::RequiresDebug => "requires.debug ",
                    crate::ContractKind::Ensures => "ensures ",
                });
                v.expression(contract.condition);
            }
        });
    }

    /// `where This: A + B, 'b: 'a`, nothing when there is neither.
    fn where_clause(&mut self, this_bounds: &[crate::TypeNode], lifetimes: &[LifetimeParameter]) {
        let mut separator = " where ";
        if !this_bounds.is_empty() {
            self.write(separator);
            self.write("This");
            self.bounds(this_bounds, &[]);
            separator = ", ";
        }

        for parameter in lifetimes.iter().filter(|it| !it.outlives.is_empty()) {
            self.write(separator);
            parameter.visualize(self);
            separator = ", ";
        }
    }

    /// `name(a int) ret`, with `Type.` in front for a method when `with_receiver`.
    pub(super) fn signature(&mut self, signature: &InnerFunctionSignature, with_receiver: bool) {
        self.attributes(&signature.attributes);
        visibility(self, signature.visibility);
        match signature.modifier {
            crate::TypeModifier::Mut => (),
            crate::TypeModifier::Immut => self.write("immut "),
            crate::TypeModifier::Comptime => self.write("const "),
        }
        if signature.safety == crate::Safety::Unsafe {
            self.write("unsafe ");
        }
        if signature.asyncness.is_async() {
            self.write("async ");
        }

        // `int.name(this, a int)` for methods, `name(a int)` otherwise
        let mut this = ParameterThis::default();
        match &signature.kind {
            FunctionKind::Normal => (),
            FunctionKind::Constant => {
                self.write("const ");
                self.write(signature.name.as_str());
                self.write(" ");
                self.ty(&signature.return_type);
                return;
            }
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
            FunctionKind::Method { ty, this: flags } => {
                if with_receiver {
                    self.ty(ty);
                    self.write("::");
                    for (index, parameter) in signature.head_bounds.iter().enumerate() {
                        self.write(if index == 0 { "where " } else { ", " });
                        parameter.visualize(self);
                    }
                    if !signature.head_bounds.is_empty() {
                        self.write(" ");
                    }
                }
                this = flags.clone();
                if signature.constant {
                    self.write("const ");
                    self.write(signature.name.as_str());
                    self.write(" ");
                    self.ty(&signature.return_type);
                    return;
                }
            }
        }

        self.write(signature.name.as_str());
        generics(self, &signature.generics);
        self.write("(");

        let mut first = true;
        if this.ty.contains(ThisType::HAS_THIS) {
            if this.ty.contains(ThisType::HAS_REF) {
                self.write("&");
                if let Some(lifetime) = &this.lifetime {
                    lifetime.visualize(self);
                    self.write(" ");
                }
            }
            if this.ty.contains(ThisType::HAS_MUT) {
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
        self.where_clause(&signature.this_bounds, &signature.lifetimes);
    }
}

impl Visualize<Visualizer<'_>> for GenericType {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        if let Some(constant) = &self.constant {
            v.write("const ");
            v.write(self.name.as_str());
            v.write(" ");
            v.ty(constant);
            return;
        }
        v.write(self.name.as_str());
        v.bounds(&self.bounds, &self.lifetime_bounds);
        if let Some(default) = &self.default {
            v.write(" = ");
            v.ty(default);
        }
    }
}

impl Visualize<Visualizer<'_>> for Parameter {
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
