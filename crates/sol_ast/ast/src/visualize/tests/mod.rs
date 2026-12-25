use utils::{
    collections::{
        array::Arr,
        shared_str::{SharedStr, SharedStrFactory},
    },
    span::{FileId, Span},
};
use vocab::{DocKind, Ident, InternalType, Literal, LiteralString};

use crate::{
    Argument, AssignOperator, Asyncness, Attribute, AttributeToken, AttributeTokenKind, Body,
    BodyId, Crate, Declare, DeclareKind, Expression, ExpressionId, ExpressionKind, File, Function,
    FunctionKind, Generic, GenericType, GenericTypeKind, If, IfBranch, Import, ImportItem,
    ImportRoot, ImportTarget, InnerFunctionSignature, Lifetime, LifetimeParameter, Mutable,
    Parameter, RestMarker, Spanned, Statement, StatementId, StatementKind, StructDeclaration,
    StructField, ThisType, TypeModifier, TypeNode, TypeNodeKind, ViewKind, Visibility,
    visualize::{Visualize, Visualizer, file_to_code},
};

/// Builds small trees by hand.
struct Builder {
    krate: Crate,
    factory: SharedStrFactory,
}

impl Builder {
    fn new() -> Self {
        Self {
            krate: Crate::new(crate::CrateId::ERROR),
            factory: SharedStrFactory::new(),
        }
    }

    fn ident(&mut self, name: &str) -> Ident {
        Ident::new(&mut self.factory, name, Span::new_error())
    }

    fn expr(&mut self, kind: ExpressionKind) -> ExpressionId {
        self.krate
            .expressions
            .alloc(Expression::new(kind, Span::new_error()))
    }

    fn lit(&mut self, literal: Literal) -> ExpressionId {
        self.expr(ExpressionKind::Literal(literal))
    }

    fn uint(&mut self, value: u64) -> ExpressionId {
        self.lit(Literal::Uint(u128::from(value)))
    }

    fn var(&mut self, name: &str) -> ExpressionId {
        let ident = self.ident(name);
        self.expr(ExpressionKind::Binding(crate::VariablePattern::Variable(
            ident,
        )))
    }

    fn binary(
        &mut self,
        left: ExpressionId,
        op: crate::BinaryOperatorKind,
        right: ExpressionId,
    ) -> ExpressionId {
        self.expr(ExpressionKind::Binary {
            left,
            operator: Spanned::new(op, Span::new_error()),
            right,
        })
    }

    fn stmt(&mut self, kind: StatementKind) -> StatementId {
        self.krate
            .statements
            .alloc(Statement::new(kind, Span::new_error()))
    }

    fn expr_stmt(&mut self, value: ExpressionId, ends_semicolon: bool) -> StatementId {
        self.stmt(StatementKind::Expression {
            value,
            ends_semicolon,
        })
    }

    fn body(&mut self, statements: Vec<StatementId>) -> BodyId {
        self.krate.bodies.alloc_new(|id| Body {
            id,
            span: Span::new_error(),
            statements: Arr::from_vec(statements),
        })
    }

    fn internal(&mut self, ty: InternalType) -> TypeNode {
        TypeNodeKind::Internal(ty).at(Span::new_error())
    }

    fn file(&self, imports: Vec<Import>, items: Vec<StatementId>) -> File {
        File {
            id: FileId::ERROR,
            attributes: Arr::new(),
            imports: Arr::from_vec(imports),
            items: Arr::from_vec(items),
        }
    }

    fn print(&self, items: Vec<StatementId>) -> String {
        file_to_code(&self.krate, &self.file(vec![], items))
    }

    /// `import <root>.<segments>`, the package name is the last segment.
    fn package_import(&mut self, root: ImportRoot, segments: &[&str]) -> Import {
        let name = self.ident(segments.last().expect("segments"));
        self.import(root, segments, ImportTarget::Package { name })
    }

    fn import(&mut self, root: ImportRoot, segments: &[&str], target: ImportTarget) -> Import {
        let segments: Vec<Ident> = segments.iter().map(|s| self.ident(s)).collect();
        Import {
            attributes: Default::default(),
            visibility: Visibility::Private,
            root,
            segments: Arr::from_vec(segments),
            target,
            alias: None,
            span: Span::new_error(),
        }
    }
}

use crate::BinaryOperatorKind::{Add, Mul};

fn function(
    b: &mut Builder,
    kind: FunctionKind,
    params: Vec<(bool, &str, InternalType)>,
    ret: Option<InternalType>,
    body: Vec<StatementId>,
) -> StatementId {
    function_with_visibility(b, kind, params, ret, body, Visibility::default())
}

fn function_with_visibility(
    b: &mut Builder,
    kind: FunctionKind,
    params: Vec<(bool, &str, InternalType)>,
    ret: Option<InternalType>,
    body: Vec<StatementId>,
    visibility: Visibility,
) -> StatementId {
    let parameter: Vec<Parameter> = params
        .into_iter()
        .map(|(is_mut, name, ty)| {
            let mutable = if is_mut { Mutable::Mut } else { Mutable::Immut };
            Parameter {
                attributes: Arr::new(),
                mutable,
                name: b.ident(name),
                ty: b.internal(ty),
                default: None,
            }
        })
        .collect();
    let return_type = b.internal(ret.unwrap_or(InternalType::None));
    let name = b.ident("add");
    let body = b.body(body);
    let id = b.krate.functions.alloc(Function {
        signature: InnerFunctionSignature {
            this_bounds: Arr::new(),
            contracts: Arr::new(),
            span: Span::new_error(),
            attributes: Arr::new(),
            lifetimes: Arr::new(),
            name,
            kind,
            return_type,
            generics: Arr::new(),
            modifier: TypeModifier::Mut,
            asyncness: Asyncness::Sync,
            safety: crate::Safety::Safe,
            parameters: Arr::from_vec(parameter),
            visibility,
        }
        .into(),
        body,
    });
    b.stmt(StatementKind::Function(id))
}

impl Builder {
    fn krate_str(&mut self, text: &str) -> utils::collections::shared_str::SharedStr {
        self.factory.get_shared_str(text)
    }
}

impl Builder {
    fn lifetime(&mut self, name: &str) -> Lifetime {
        Lifetime::new(self.ident(name))
    }

    fn type_text(&self, ty: &TypeNode) -> String {
        use crate::visualize::{Visualize, Visualizer};
        let mut visualizer = Visualizer::new(&self.krate);
        ty.visualize(&mut visualizer);
        visualizer.finish()
    }

    /// Replaces the signature of the function behind `statement` after `edit` changed a copy of it.
    fn edit_signature(
        &mut self,
        statement: StatementId,
        edit: impl FnOnce(&mut Builder, &mut InnerFunctionSignature),
    ) {
        let Ok(StatementKind::Function(id)) =
            self.krate.statements.get(statement).map(|s| s.kind.clone())
        else {
            panic!("not a function statement");
        };

        let mut signature = (*self.krate.functions.force_get_mut(id).signature).clone();
        edit(self, &mut signature);
        self.krate.functions.force_get_mut(id).signature = signature.into();
    }
}

fn plain_attribute(b: &mut Builder, name: &str, arguments: Option<Vec<&str>>) -> Attribute {
    let mut attribute = Attribute::new(SharedStr::new(name), Span::new_error());
    attribute.arguments = arguments.map(|names| {
        let tokens = names
            .into_iter()
            .map(|argument| word(b, argument))
            .collect();
        Arr::from_vec(tokens)
    });
    attribute
}

impl Builder {
    /// `Point{x: 1}`
    fn point(&mut self) -> ExpressionId {
        let name = self.ident("Point");
        let field = self.ident("x");
        let value = self.uint(1);
        self.expr(ExpressionKind::Struct(crate::StructLiteral {
            name,
            generics: Arr::new(),
            fields: Arr::from_vec(vec![crate::FieldValue {
                name: field,
                value: Some(value),
            }]),
            rest: RestMarker::Absent,
        }))
    }

    fn if_with(&mut self, condition: ExpressionId) -> StatementId {
        let then = self.body(vec![]);
        let node = self.expr(ExpressionKind::If(If {
            condition,
            then,
            branch: None,
        }));
        self.expr_stmt(node, false)
    }
}

fn tokens_of(tokens: Vec<AttributeToken>) -> Arr<AttributeToken> {
    Arr::from_vec(tokens)
}

/// An identifier argument.
fn word(b: &mut Builder, text: &str) -> AttributeToken {
    let ident = b.ident(text);
    AttributeToken::new(AttributeTokenKind::Ident, ident.str, Span::new_error())
}

/// An argument that is a symbol, such as `,` or `(`.
fn punct(kind: AttributeTokenKind, text: &str) -> AttributeToken {
    AttributeToken::new(kind, SharedStr::new(text), Span::new_error())
}

mod attributes;
mod expressions;
mod functions;
mod imports;
mod statements;
mod types;
