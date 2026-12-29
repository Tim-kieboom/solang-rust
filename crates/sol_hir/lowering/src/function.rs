//! One function: its signature, its parameters and its body.

use ast::{FunctionKind, GenericTypeKind, InnerFunctionSignature, TypeNode, TypeNodeKind};
use collect::{DefId, Viewer};
use hir::{
    Body, BodyBuilder, BodyId, BodyKind, ExpressionId, GenericParameter, Generics, Item, ItemKind,
    Parameter,
};
use utils::collections::shared_str::SharedStr;
use utils::{collections::array::Arr, span::Span};

use crate::scope::Ambient;
use crate::{context::Context, scope::BodyState};

pub(crate) struct FunctionSource<'f> {
    pub(crate) owner: DefId,
    pub(crate) viewer: Viewer,
    pub(crate) signature: &'f InnerFunctionSignature,
    /// `None` for a trait method without a default
    pub(crate) body: Option<ast::BodyId>,
    /// set for a function of an `extern` block
    pub(crate) foreign: Option<ast::Foreign>,
    pub(crate) span: Span,
    /// the generic parameters of the trait or impl around the function
    pub(crate) outer: Vec<ScopedGeneric>,
    /// a method written on a type head (not in a trait or impl) declares the generics of that head
    pub(crate) declares_head: bool,
}

/// A generic parameter in scope: what a type name `T` means.
#[derive(Debug, Clone)]
pub(crate) struct ScopedGeneric {
    pub(crate) name: SharedStr,
    pub(crate) owner: DefId,
    pub(crate) index: u32,
    /// `const N uint`: the name also stands for a value
    pub(crate) constant: bool,
}

/// Lowers the bodies of one owner. A function, its default arguments, its contracts and every closure in them
/// are bodies of the same owner, numbered in the order they are lowered.
pub(crate) struct Lowerer<'c, 'a> {
    pub(crate) cx: &'c mut Context<'a>,
    pub(crate) viewer: Viewer,
    pub(crate) owner: DefId,
    next_body: u32,
    /// who declares the generic parameters that are lowered: the owner, or the function inside its body
    generic_owner: DefId,
    /// the generic parameters in scope, the innermost last
    pub(crate) generics: Vec<ScopedGeneric>,
    /// a method: `this` is its receiver
    pub(crate) has_this: bool,
    pub(crate) stack: Vec<BodyState>,
    /// see [`Ambient`]
    pub(crate) ambient: Ambient,
    /// while the alternatives after the first of an or-pattern are lowered: a name they bind is the local the
    /// first alternative bound
    pub(crate) reuse_bindings: bool,
    /// the depth in `stack` of the innermost nested function: bodies from there on cannot read locals below it
    pub(crate) barrier: usize,
}

impl<'c, 'a> Lowerer<'c, 'a> {
    /// The lowerer of one owner, with `generics` of the items around it in scope.
    pub(crate) fn new(
        cx: &'c mut Context<'a>,
        viewer: Viewer,
        owner: DefId,
        generics: Vec<ScopedGeneric>,
    ) -> Self {
        let ambient = cx.ambient.clone();
        Lowerer {
            ambient,
            cx,
            viewer,
            owner,
            next_body: 0,
            generic_owner: owner,
            generics,
            has_this: false,
            stack: Vec::new(),
            reuse_bindings: false,
            barrier: 0,
        }
    }

    pub(crate) fn lower_function(cx: &'c mut Context<'a>, source: FunctionSource<'_>) {
        let signature = source.signature;
        let mut lowerer = Lowerer::new(cx, source.viewer, source.owner, source.outer);
        lowerer.has_this = matches!(signature.kind, FunctionKind::Method { .. });
        let head = if source.declares_head {
            head_generics(signature)
        } else {
            Vec::new()
        };
        let mut item = lowerer.function_item(signature, source.body, source.span, head);
        if let ItemKind::Function(function) = &mut item.kind {
            function.foreign = source.foreign;
        }
        lowerer.cx.hir.insert_item(item);
    }

    fn function_item(
        &mut self,
        signature: &InnerFunctionSignature,
        body: Option<ast::BodyId>,
        span: Span,
        head: Vec<ast::GenericType>,
    ) -> Item {
        let body = body.map(|body| (self.next_body_id(), body));
        let function = self.function(signature, body, head);
        Item {
            def: self.owner,
            span,
            attributes: signature.attributes.clone(),
            visibility: signature.visibility,
            kind: ItemKind::Function(Box::new(function)),
        }
    }

    /// A function that is not an item of a package. It is an item of its own all the same, under the id that
    /// [`DefId::nested`] makes of its body, so that the later stages treat it like any function.
    pub(crate) fn lower_nested(
        &mut self,
        id: BodyId,
        signature: &InnerFunctionSignature,
        body: ast::BodyId,
        span: Span,
    ) {
        let def = DefId::nested(id.owner(), id.index());
        let generic_owner = std::mem::replace(&mut self.generic_owner, def);
        let generics = std::mem::take(&mut self.generics);
        let has_this = std::mem::replace(&mut self.has_this, false);
        let barrier = std::mem::replace(&mut self.barrier, self.stack.len());

        let function = self.function(signature, Some((id, body)), Vec::new());
        self.cx.hir.insert_item(Item {
            def,
            span,
            attributes: signature.attributes.clone(),
            visibility: signature.visibility,
            kind: ItemKind::Function(Box::new(function)),
        });

        self.generics = generics;
        self.generic_owner = generic_owner;
        self.has_this = has_this;
        self.barrier = barrier;
    }

    fn function(
        &mut self,
        signature: &InnerFunctionSignature,
        body: Option<(BodyId, ast::BodyId)>,
        head: Vec<ast::GenericType>,
    ) -> hir::Function {
        let generics = self.generics_of(head, &signature.lifetimes, &signature.generics);

        let parameters = Arr::from_vec(
            signature
                .parameters
                .iter()
                .enumerate()
                .map(|(index, parameter)| self.parameter(parameter, &signature.parameters[..index]))
                .collect(),
        );
        let return_type = self.lower_type(&signature.return_type);
        let this_bounds = self.types(&signature.this_bounds);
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
                r#type: self.lower_type(ty),
                this: this.clone(),
            },
            FunctionKind::Cast { ty } => hir::FunctionKind::Cast {
                r#type: self.lower_type(ty),
            },
            FunctionKind::Constant => hir::FunctionKind::Constant,
        };
        let body = body.map(|(id, body)| self.function_body(id, signature, body));

        hir::Function {
            name: signature.name.clone(),
            kind,
            asyncness: signature.asyncness,
            safety: signature.safety,
            constness: match signature.modifier {
                ast::TypeModifier::Comptime => ast::Constness::Const,
                _ => ast::Constness::Runtime,
            },
            generics,
            parameters,
            return_type,
            this_bounds,
            contracts,
            body,
            foreign: None,
            constant: signature.constant,
        }
    }

    /// Declares the generic parameters of this owner (those of its type head first) and lowers their bounds.
    pub(crate) fn generics_of(
        &mut self,
        head: Vec<ast::GenericType>,
        lifetimes: &Arr<ast::LifetimeParameter>,
        declared: &[ast::GenericType],
    ) -> Generics {
        let from_head = head.len();
        let all: Vec<ast::GenericType> = head.into_iter().chain(declared.iter().cloned()).collect();

        for (index, parameter) in all.iter().enumerate() {
            self.generics.push(ScopedGeneric {
                name: parameter.name.str.clone(),
                owner: self.generic_owner,
                index: index as u32,
                constant: parameter.constant.is_some(),
            });
        }

        let parameters = all
            .iter()
            .map(|parameter| GenericParameter {
                name: parameter.name.clone(),
                constant: parameter
                    .constant
                    .as_ref()
                    .map(|r#type| self.lower_type(r#type)),
                bounds: self.types(&parameter.bounds),
                lifetime_bounds: parameter.lifetime_bounds.clone(),
                default: parameter
                    .default
                    .as_ref()
                    .map(|default| self.lower_type(default)),
            })
            .collect();

        Generics {
            lifetimes: lifetimes.clone(),
            parameters: Arr::from_vec(parameters),
            from_head,
        }
    }

    /// One parameter; its default sees the parameters `before` it (GRAMMAR 5.38).
    fn parameter(&mut self, parameter: &ast::Parameter, before: &[ast::Parameter]) -> Parameter {
        let span = parameter.name.span;
        Parameter {
            attributes: parameter.attributes.clone(),
            name: parameter.name.clone(),
            mutable: parameter.mutable,
            r#type: self.lower_type(&parameter.ty),
            default: parameter
                .default
                .map(|value| self.standalone_body(BodyKind::Default, value, before, span)),
        }
    }

    /// The body of the function: its parameters are locals, its value the block.
    fn function_body(
        &mut self,
        id: BodyId,
        signature: &ast::InnerFunctionSignature,
        body: ast::BodyId,
    ) -> BodyId {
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
            self.bind(&SharedStr::new("result"), local, signature.span);
        }
        let value = self.expression(contract.condition);
        self.pop_body(value)
    }

    /// A body that is one expression (a default argument, a contract, an initializer), with `parameters`
    /// in scope. What is wrong with their names is reported by the body of their function, not again here.
    pub(crate) fn standalone_body(
        &mut self,
        kind: BodyKind,
        value: ast::ExpressionId,
        parameters: &[ast::Parameter],
        span: Span,
    ) -> BodyId {
        let id = self.next_body_id();
        self.push_body(id, kind, span);
        for parameter in parameters {
            let local = self
                .top()
                .builder
                .param(parameter.name.clone(), parameter.mutable);
            self.rebind(&parameter.name.str, local);
        }
        let value = self.expression(value);
        self.pop_body(value)
    }

    fn declare_parameters(&mut self, parameters: &[ast::Parameter]) {
        for parameter in parameters {
            let local = self
                .top()
                .builder
                .param(parameter.name.clone(), parameter.mutable);
            self.bind(&parameter.name.str, local, parameter.name.span);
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

/// Puts the bounds a block or an impl has on the parameters of its head on those parameters.
pub(crate) fn add_head_bounds(head: &mut [ast::GenericType], bounds: &[ast::GenericType]) {
    for parameter in head {
        let bounded = bounds
            .iter()
            .find(|it| it.name.as_str() == parameter.name.as_str());
        if let Some(bounded) = bounded {
            parameter.bounds = bounded.bounds.clone();
            parameter.lifetime_bounds = bounded.lifetime_bounds.clone();
        }
    }
}

/// The parameters a type head declares: the bare names among the arguments of `Entry<T>::`.
pub(crate) fn head_generics(signature: &InnerFunctionSignature) -> Vec<ast::GenericType> {
    match &signature.kind {
        FunctionKind::Method { ty, .. } | FunctionKind::Cast { ty } => {
            let mut head = type_head_generics(ty, signature.span);
            add_head_bounds(&mut head, &signature.head_bounds);
            head
        }
        FunctionKind::Normal | FunctionKind::Constant => Vec::new(),
    }
}

pub(crate) fn type_head_generics(head: &TypeNode, span: Span) -> Vec<ast::GenericType> {
    // `Map<K, V>.Entry`: the parameters are the owner's
    if let TypeNodeKind::Member { owner, .. } = &head.kind {
        return type_head_generics(owner, span);
    }
    let TypeNodeKind::Generic { args, .. } = &head.kind else {
        return Vec::new();
    };
    args.iter()
        .filter_map(|argument| match argument {
            GenericTypeKind::Type(TypeNode {
                kind: TypeNodeKind::Custom(name),
                ..
            }) => Some(ast::GenericType {
                constant: None,
                name: vocab::Ident {
                    span,
                    str: name.clone(),
                },
                bounds: Arr::new(),
                lifetime_bounds: Arr::new(),
                default: None,
            }),
            _ => None,
        })
        .collect()
}
