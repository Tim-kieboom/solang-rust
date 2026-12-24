//! One function: its signature, its parameters and its body.

use ast::{Function, FunctionKind, Generic};
use collect::{DefId, Viewer};
use hir::{
    Body, BodyBuilder, BodyId, BodyKind, ExpressionId, GenericParameter, Generics, Item, ItemKind,
    Parameter,
};
use utils::{collections::array::Arr, span::Span};

use crate::{context::Context, scope::BodyState};

pub(crate) struct FunctionSource<'f> {
    pub(crate) owner: DefId,
    pub(crate) viewer: Viewer,
    pub(crate) function: &'f Function,
    pub(crate) span: Span,
    pub(crate) is_method: bool,
}

/// Lowers the bodies of one owner. A function, its default arguments, its contracts and every closure in them
/// are bodies of the same owner, numbered in the order they are lowered.
pub(crate) struct Lowerer<'c, 'a> {
    pub(crate) cx: &'c mut Context<'a>,
    pub(crate) viewer: Viewer,
    pub(crate) owner: DefId,
    next_body: u32,
    /// the generic parameters of the function, by position
    pub(crate) generics: Vec<String>,
    /// a method: `this` is its receiver
    pub(crate) has_this: bool,
    pub(crate) stack: Vec<BodyState>,
    /// while the alternatives after the first of an or-pattern are lowered: a name they bind is the local the
    /// first alternative bound
    pub(crate) reuse_bindings: bool,
}

impl<'c, 'a> Lowerer<'c, 'a> {
    pub(crate) fn lower_function(cx: &'c mut Context<'a>, source: FunctionSource<'_>) {
        let mut lowerer = Lowerer {
            cx,
            viewer: source.viewer,
            owner: source.owner,
            next_body: 0,
            generics: Vec::new(),
            has_this: source.is_method,
            stack: Vec::new(),
            reuse_bindings: false,
        };
        let item = lowerer.function_item(source.function, source.span);
        lowerer.cx.hir.insert_item(item);
    }

    fn function_item(&mut self, function: &Function, span: Span) -> Item {
        let signature = &function.signature;
        let generics = self.generics_of(signature);

        let parameters = Arr::from_vec(
            signature
                .parameters
                .iter()
                .map(|parameter| self.parameter(parameter))
                .collect(),
        );
        let return_type = self.lower_type(&signature.return_type, signature.span);
        let contracts = Arr::from_vec(
            signature
                .contracts
                .iter()
                .map(|contract| hir::Contract {
                    kind: contract.kind,
                    condition: self.contract_body(signature, contract),
                })
                .collect(),
        );
        let kind = match &signature.kind {
            FunctionKind::Normal => hir::FunctionKind::Normal,
            FunctionKind::Method { ty, this } => hir::FunctionKind::Method {
                r#type: self.lower_type(ty, signature.span),
                this: this.clone(),
            },
            FunctionKind::Cast { ty } => hir::FunctionKind::Cast {
                r#type: self.lower_type(ty, signature.span),
            },
        };
        let body = Some(self.function_body(signature, function.body));

        Item {
            def: self.owner,
            span,
            attributes: signature.attributes.clone(),
            visibility: signature.visibility,
            kind: ItemKind::Function(Box::new(hir::Function {
                name: signature.name.clone(),
                kind,
                asyncness: signature.asyncness,
                constness: ast::Constness::Runtime,
                generics,
                parameters,
                return_type,
                contracts,
                body,
            })),
        }
    }

    /// The generic parameters, in scope for every type and body of the function.
    fn generics_of(&mut self, signature: &ast::InnerFunctionSignature) -> Generics {
        self.generics = signature
            .generics
            .iter()
            .filter_map(|generic| match generic {
                Generic::Type(parameter) => Some(parameter.name.as_str().to_owned()),
                Generic::Lifetime(_) => None,
            })
            .collect();

        let parameters = signature
            .generics
            .iter()
            .filter_map(|generic| match generic {
                Generic::Type(parameter) => Some(parameter),
                Generic::Lifetime(_) => None,
            })
            .map(|parameter| GenericParameter {
                name: parameter.name.clone(),
                bounds: self.types(&parameter.bounds, signature.span),
                lifetime_bounds: parameter.lifetime_bounds.clone(),
                default: parameter
                    .default
                    .as_ref()
                    .map(|default| self.lower_type(default, signature.span)),
            })
            .collect();

        Generics {
            lifetimes: signature.lifetimes.clone(),
            parameters: Arr::from_vec(parameters),
        }
    }

    fn parameter(&mut self, parameter: &ast::Parameter) -> Parameter {
        let span = parameter.name.span;
        Parameter {
            attributes: parameter.attributes.clone(),
            name: parameter.name.clone(),
            mutable: parameter.mutable,
            r#type: self.lower_type(&parameter.ty, span),
            default: parameter
                .default
                .map(|value| self.standalone_body(BodyKind::Default, value, &[], span)),
        }
    }

    /// The body of the function: its parameters are locals, its value the block.
    fn function_body(
        &mut self,
        signature: &ast::InnerFunctionSignature,
        body: ast::BodyId,
    ) -> BodyId {
        let id = self.next_body_id();
        let span = self.cx.krate.bodies().force_get(body).span;
        self.push_body(id, BodyKind::Function, span);
        self.declare_parameters(&signature.parameters);

        let value = self.body_block(body);
        self.pop_body(value)
    }

    /// A `requires` or `ensures` condition, which reads the parameters.
    fn contract_body(
        &mut self,
        signature: &ast::InnerFunctionSignature,
        contract: &ast::Contract,
    ) -> BodyId {
        let id = self.next_body_id();
        self.push_body(id, BodyKind::Contract, signature.span);
        self.declare_parameters(&signature.parameters);
        if contract.kind == ast::ContractKind::Ensures {
            // `result` is the value the function returns
            let name = vocab::Ident {
                span: signature.span,
                str: utils::collections::shared_str::SharedStr::new("result"),
            };
            let local = self.top().builder.local(name, ast::Mutable::Immut);
            self.bind("result", local, signature.span);
        }
        let value = self.expression(contract.condition);
        self.pop_body(value)
    }

    /// A body that is one expression (a default argument, a contract, an initializer), with `parameters`
    /// in scope.
    pub(crate) fn standalone_body(
        &mut self,
        kind: BodyKind,
        value: ast::ExpressionId,
        parameters: &[ast::Parameter],
        span: Span,
    ) -> BodyId {
        let id = self.next_body_id();
        self.push_body(id, kind, span);
        self.declare_parameters(parameters);
        let value = self.expression(value);
        self.pop_body(value)
    }

    fn declare_parameters(&mut self, parameters: &[ast::Parameter]) {
        for parameter in parameters {
            let local = self
                .top()
                .builder
                .param(parameter.name.clone(), parameter.mutable);
            self.bind(parameter.name.as_str(), local, parameter.name.span);
        }
    }

    pub(crate) fn next_body_id(&mut self) -> BodyId {
        let id = BodyId::new(self.owner, self.next_body);
        self.next_body += 1;
        id
    }

    pub(crate) fn push_body(&mut self, id: BodyId, kind: BodyKind, span: Span) {
        self.stack
            .push(BodyState::new(BodyBuilder::new(id, kind, span)));
    }

    /// Finishes the body on top of the stack with `value` and stores it in the crate.
    pub(crate) fn pop_body(&mut self, value: ExpressionId) -> BodyId {
        let state = self.stack.pop().expect("a body is being lowered");
        let body: Body = state.builder.finish(value);
        let id = body.id();
        self.cx.hir.insert_body(body);
        id
    }
}

pub(crate) fn mutability(modifier: ast::TypeModifier) -> ast::Mutable {
    if modifier == ast::TypeModifier::Mut {
        ast::Mutable::Mut
    } else {
        ast::Mutable::Immut
    }
}
